//! Reads from and writes to a shell.

pub use system::{Reader, open};

#[cfg(unix)]
mod system {
    use std::fs::File;
    use std::io::{ErrorKind, Read, Write};
    use std::os::fd::{AsRawFd, BorrowedFd};

    use portable_pty::MasterPty;

    /// macOS returns at most this much from one read. A full piece means that more is on its way.
    const FULL_PIECE: usize = 1024;
    /// Sleeping for each piece would halve the speed, so a busy reader retries first.
    const RETRIES: u32 = 16;

    pub struct Reader {
        file: File,
        is_busy: bool,
    }

    pub struct Writer(File);

    pub fn open(master: &dyn MasterPty) -> (Reader, Writer) {
        let master = unsafe { BorrowedFd::borrow_raw(master.as_raw_fd().unwrap()) };
        let flags = unsafe { libc::fcntl(master.as_raw_fd(), libc::F_GETFL) };
        let set = unsafe { libc::fcntl(master.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK) };
        assert!(flags != -1 && set != -1, "{}", std::io::Error::last_os_error());
        let copy = || File::from(master.try_clone_to_owned().unwrap());
        (Reader { file: copy(), is_busy: false }, Writer(copy()))
    }

    impl Reader {
        /// Waits for output, then gathers as much as is ready. Returns 0 when the shell has ended.
        pub fn read(&mut self, buffer: &mut [u8]) -> usize {
            let mut total = 0;
            let mut retries = 0;
            while total < buffer.len() {
                match self.file.read(&mut buffer[total..]) {
                    Ok(0) => break,
                    Ok(count) => {
                        total += count;
                        retries = 0;
                    }
                    Err(error) if error.kind() == ErrorKind::Interrupted => {}
                    Err(error) if error.kind() == ErrorKind::WouldBlock => {
                        let is_busy = self.is_busy || total >= FULL_PIECE;
                        if is_busy && retries < RETRIES {
                            retries += 1;
                        } else if total > 0 {
                            break;
                        } else {
                            self.is_busy = false;
                            wait(&self.file, libc::POLLIN);
                        }
                    }
                    // macOS reports an error, not an empty read, when the shell ends.
                    Err(_) => break,
                }
            }
            self.is_busy = total >= FULL_PIECE;
            total
        }
    }

    impl Writer {
        pub fn write(&mut self, mut bytes: &[u8]) -> std::io::Result<()> {
            while !bytes.is_empty() {
                match self.0.write(bytes) {
                    Ok(count) => bytes = &bytes[count..],
                    Err(error) if error.kind() == ErrorKind::Interrupted => {}
                    Err(error) if error.kind() == ErrorKind::WouldBlock => wait(&self.0, libc::POLLOUT),
                    Err(error) => return Err(error),
                }
            }
            Ok(())
        }
    }

    fn wait(file: &File, events: libc::c_short) {
        let mut poll = libc::pollfd { fd: file.as_raw_fd(), events, revents: 0 };
        unsafe { libc::poll(&mut poll, 1, -1) };
    }
}

#[cfg(windows)]
mod system {
    use std::io::{Read, Write};

    use portable_pty::MasterPty;

    pub struct Reader(Box<dyn Read + Send>);
    pub struct Writer(Box<dyn Write + Send>);

    pub fn open(master: &dyn MasterPty) -> (Reader, Writer) {
        (Reader(master.try_clone_reader().unwrap()), Writer(master.take_writer().unwrap()))
    }

    impl Reader {
        /// Returns 0 when the shell has ended.
        pub fn read(&mut self, buffer: &mut [u8]) -> usize {
            self.0.read(buffer).unwrap_or(0)
        }
    }

    impl Writer {
        pub fn write(&mut self, bytes: &[u8]) -> std::io::Result<()> {
            self.0.write_all(bytes)
        }
    }
}
