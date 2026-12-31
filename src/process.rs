//! Reads what is running in a terminal. Windows has no way to ask for these yet, so there they return nothing.

pub use system::{arguments, end_all, folder, name};

#[cfg(target_os = "macos")]
mod system {
    use std::ffi::{CStr, c_int};
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;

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

#[cfg(not(target_os = "macos"))]
mod system {
    use std::path::Path;

    pub fn name(_: i32) -> Option<String> {
        None
    }

    pub fn arguments(_: i32) -> Option<Vec<String>> {
        None
    }

    pub fn folder(_: i32) -> Option<String> {
        None
    }

    pub fn end_all(_: &Path) {}
}
