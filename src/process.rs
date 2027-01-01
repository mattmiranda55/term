//! Reads what is running in a terminal.

#[cfg(target_os = "macos")]
pub use system::{Watched, arguments, end, end_all, folder, name, owner};
#[cfg(windows)]
pub use windows::{Watched, arguments, end, folder, name};

/// What the programs in a terminal have in common: the terminal's file on macOS, and a job on Windows.
#[cfg(target_os = "macos")]
pub type Terminal = std::path::PathBuf;
#[cfg(windows)]
pub type Terminal = windows::Terminal;

#[cfg(windows)]
mod windows;

/// A process that reported something to its terminal.
pub struct Owner {
    /// Tells it apart from a later process with the same number.
    pub started: u64,
    pub folder: Option<String>,
}

#[cfg(target_os = "macos")]
mod system {
    use std::ffi::{CStr, c_int};
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;

    use super::Owner;

    /// From <sys/proc_info.h>.
    const PROC_TTY_ONLY: u32 = 3;

    pub fn name(pid: i32) -> Option<String> {
        let mut name = [0u8; 64];
        let length = unsafe { libc::proc_name(pid, name.as_mut_ptr().cast(), name.len() as u32) };
        (length > 0).then(|| String::from_utf8_lossy(&name[..length as usize]).into_owned())
    }

    /// The command line a process was started with, or nothing if it has ended or belongs to another user.
    pub fn arguments(pid: i32) -> Option<Vec<String>> {
        let mut query = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
        let mut size = 0;
        let mut read = |buffer: *mut u8, size: &mut usize| unsafe {
            libc::sysctl(query.as_mut_ptr(), 3, buffer.cast(), size, std::ptr::null_mut(), 0) == 0
        };
        if !read(std::ptr::null_mut(), &mut size) {
            return None;
        }
        let mut bytes = vec![0; size];
        if !read(bytes.as_mut_ptr(), &mut size) || size <= size_of::<c_int>() {
            return None;
        }
        bytes.truncate(size);

        // The layout is the argument count, the program's path, padding zeros, then each argument ending in a zero.
        let (count, rest) = bytes.split_at(size_of::<c_int>());
        let count = c_int::from_ne_bytes(count.try_into().unwrap()) as usize;
        let path_end = rest.iter().position(|byte| *byte == 0)?;
        let start = path_end + rest[path_end..].iter().position(|byte| *byte != 0)?;
        let arguments = rest[start..].split(|byte| *byte == 0).take(count);
        Some(arguments.map(|argument| String::from_utf8_lossy(argument).into_owned()).collect())
    }

    /// The folder a process is in.
    pub fn folder(pid: i32) -> Option<String> {
        let mut info: libc::proc_vnodepathinfo = unsafe { std::mem::zeroed() };
        let size = size_of::<libc::proc_vnodepathinfo>() as c_int;
        let read = unsafe {
            libc::proc_pidinfo(pid, libc::PROC_PIDVNODEPATHINFO, 0, (&raw mut info).cast(), size)
        };
        if read != size {
            return None;
        }
        let path = unsafe { CStr::from_ptr(info.pvi_cdir.vip_path.as_ptr().cast()) };
        Some(path.to_string_lossy().into_owned()).filter(|path| !path.is_empty())
    }

    /// None unless it is the user's own process on this terminal.
    pub fn owner(pid: i32, terminal: &Path) -> Option<Owner> {
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = size_of::<libc::proc_bsdinfo>() as c_int;
        let read = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size) };
        let device = terminal.metadata().ok()?.rdev() as u32;
        let is_own = read == size && info.e_tdev == device && info.pbi_uid == unsafe { libc::getuid() };
        let started = info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec;
        is_own.then(|| Owner { started, folder: folder(pid) })
    }

    /// A process to look at again later.
    pub struct Watched(i32);

    impl Watched {
        pub fn new(pid: i32) -> Option<Watched> {
            Some(Watched(pid))
        }

        /// None while it runs, and then whether it failed. macOS tells that only to the shell.
        pub fn has_failed(&self) -> Option<bool> {
            (unsafe { libc::kill(self.0, 0) } != 0).then_some(false)
        }
    }

    /// Asks a process to end.
    pub fn end(pid: i32) {
        unsafe { libc::kill(pid, libc::SIGTERM) };
    }

    /// Ends every process on a terminal, including background jobs.
    pub fn end_all(terminal: &Path) {
        let Ok(device) = terminal.metadata() else { return };
        let device = device.rdev() as u32;
        let size = unsafe { libc::proc_listpids(PROC_TTY_ONLY, device, std::ptr::null_mut(), 0) };
        let mut pids = vec![0i32; size.max(0) as usize / size_of::<i32>()];
        let used = unsafe { libc::proc_listpids(PROC_TTY_ONLY, device, pids.as_mut_ptr().cast(), size) };
        pids.truncate(used.max(0) as usize / size_of::<i32>());
        for pid in pids.into_iter().filter(|pid| *pid > 0) {
            unsafe { libc::kill(pid, libc::SIGHUP) };
        }
    }
}
