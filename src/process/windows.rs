//! Reads the programs in a terminal on Windows. They are kept in a job, because a program's parent can be gone:
//! Git Bash starts each program through a copy of itself that ends right away.

use std::ffi::c_void;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};

/// The console itself is a program too, and says nothing about what the user runs.
const CONSOLES: [&str; 2] = ["conhost", "openconsole"];
/// They stay after the setup file of a shell started them.
const HELPERS: [&str; 2] = ["ssh-agent", "gpg-agent"];
/// These do not tell Windows which folder they are in.
const SILENT_SHELLS: [&str; 2] = ["powershell", "pwsh"];

const QUERY: u32 = 0x0400;
const READ_MEMORY: u32 = 0x0010;
const TERMINATE: u32 = 0x0001;
const PROCESS_IDS: i32 = 3;
const STILL_RUNNING: u32 = 259;

#[repr(C)]
#[derive(Default)]
struct ProcessIds {
    assigned: u32,
    listed: u32,
    ids: [usize; 32],
}

#[repr(C)]
struct Basics {
    status: usize,
    environment: usize,
    affinity: usize,
    priority: usize,
    process: usize,
    parent: usize,
}

/// The start of what Windows keeps in each process about how it was started.
#[repr(C)]
#[derive(Clone, Copy)]
struct Parameters {
    sizes: [u32; 4],
    console: usize,
    console_flags: usize,
    streams: [usize; 3],
    folder: Text,
    folder_handle: usize,
    libraries: Text,
    path: Text,
    command: Text,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Text {
    bytes: u16,
    capacity: u16,
    start: usize,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateJobObjectW(security: *const c_void, name: *const u16) -> RawHandle;
    fn AssignProcessToJobObject(job: RawHandle, process: RawHandle) -> i32;
    fn QueryInformationJobObject(job: RawHandle, kind: i32, data: *mut c_void, size: u32, used: *mut u32) -> i32;
    fn OpenProcess(access: u32, inherits: i32, process: u32) -> RawHandle;
    fn GetExitCodeProcess(process: RawHandle, code: *mut u32) -> i32;
    fn TerminateProcess(process: RawHandle, code: u32) -> i32;
    fn GetProcessTimes(process: RawHandle, started: *mut u64, ended: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
    fn QueryFullProcessImageNameW(process: RawHandle, flags: u32, name: *mut u16, length: *mut u32) -> i32;
    fn ReadProcessMemory(process: RawHandle, from: usize, to: *mut c_void, size: usize, read: *mut usize) -> i32;
    fn LocalFree(memory: *mut c_void) -> *mut c_void;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn CommandLineToArgvW(line: *const u16, count: *mut i32) -> *mut *mut u16;
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryInformationProcess(process: RawHandle, kind: i32, data: *mut c_void, size: u32, used: *mut u32) -> i32;
}

fn open(process: i32, access: u32) -> Option<OwnedHandle> {
    // SAFETY: a handle that was opened belongs to us.
    unsafe {
        let handle = OpenProcess(access, 0, process as u32);
        (!handle.is_null()).then(|| OwnedHandle::from_raw_handle(handle))
    }
}

/// Every program that was started in one terminal.
pub struct Terminal(OwnedHandle);

impl Terminal {
    /// Call this right after the shell starts. What it started before that is not seen.
    pub fn new(shell: RawHandle) -> Option<Terminal> {
        // SAFETY: a job that was made belongs to us.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            let job = Terminal(OwnedHandle::from_raw_handle(job));
            // Programs may not leave it, which is the standard. Git Bash takes all of its programs out when it can.
            (AssignProcessToJobObject(job.0.as_raw_handle(), shell) != 0).then_some(job)
        }
    }

    fn processes(&self) -> Vec<Process> {
        let mut list = ProcessIds::default();
        let size = size_of::<ProcessIds>() as u32;
        // When there are more, Windows fills the list and reports an error. The first ones are enough.
        // SAFETY: the size tells how much may be written.
        unsafe {
            let data = (&raw mut list).cast();
            QueryInformationJobObject(self.0.as_raw_handle(), PROCESS_IDS, data, size, std::ptr::null_mut())
        };
        let count = (list.listed as usize).min(list.ids.len());
        list.ids[..count].iter().filter_map(|id| Process::read(*id as i32)).collect()
    }

    /// The shell, and the program that runs in it.
    pub fn running(&self, started: i32) -> (i32, Option<i32>) {
        let all = self.processes();
        let Some(mut shell) = all.iter().find(|process| process.id == started) else { return (started, None) };
        // Git's own bash.exe only starts the real one.
        let path = shell.path.to_lowercase();
        if path.ends_with(r"\bin\bash.exe") && !path.ends_with(r"\usr\bin\bash.exe") {
            let real = all.iter().filter(|child| child.is_from(shell) && child.name() == "bash");
            shell = real.min_by_key(|child| child.started).unwrap_or(shell);
        }
        let is_console = |process: &Process| CONSOLES.contains(&process.name().as_str());
        let has_own_console = |process: &Process| all.iter().any(|other| is_console(other) && other.is_from(process));
        // Git Bash stays around a Windows program as a copy of itself.
        let is_copy = |process: &Process| process.is_from(shell) && process.path == shell.path;
        let is_program = |process: &&Process| {
            process.id != shell.id
                && process.id != started
                && process.has_console
                && !is_console(process)
                && !HELPERS.contains(&process.name().as_str())
                && !is_copy(process)
                && !has_own_console(process)
        };
        let programs: Vec<&Process> = all.iter().filter(is_program).collect();
        // The newest, without what it started itself. An older one is most likely in the background.
        let first = programs.iter().filter(|program| !programs.iter().any(|parent| program.is_from(parent)));
        (shell.id, first.max_by_key(|program| program.started).map(|program| program.id))
    }
}

#[derive(Debug)]
struct Process {
    id: i32,
    parent: i32,
    started: u64,
    path: String,
    has_console: bool,
}

impl Process {
    fn read(id: i32) -> Option<Process> {
        let handle = open(id, QUERY | READ_MEMORY)?;
        let (mut started, mut rest) = (0, [0u64; 3]);
        let mut path = [0u16; 1024];
        let mut length = path.len() as u32;
        let handle = handle.as_raw_handle();
        // SAFETY: each call gets room for what it writes.
        let is_known = unsafe {
            let [ended, kernel, user] = &mut rest;
            GetProcessTimes(handle, &mut started, ended, kernel, user) != 0
                && QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut length) != 0
        };
        let path = String::from_utf16_lossy(&path[..length as usize]);
        let (parent, parameters) = parameters(handle)?;
        is_known.then_some(Process { id, parent, started, path, has_console: parameters.console != 0 })
    }

    /// Numbers are used again, so a parent also has to be older.
    fn is_from(&self, parent: &Process) -> bool {
        self.parent == parent.id && self.started >= parent.started
    }

    /// In small letters, because Windows does not care and some programs are all capitals.
    fn name(&self) -> String {
        let name = self.path.rsplit('\\').next().unwrap().to_lowercase();
        name.strip_suffix(".exe").map_or(name.clone(), str::to_string)
    }
}

fn read_memory<T: Copy>(process: RawHandle, from: usize) -> Option<T> {
    let mut value = std::mem::MaybeUninit::<T>::uninit();
    let (size, mut read) = (size_of::<T>(), 0);
    // SAFETY: the value is used only when all of it was written, and callers ask for plain numbers.
    unsafe {
        let is_read = ReadProcessMemory(process, from, value.as_mut_ptr().cast(), size, &mut read) != 0;
        (is_read && read == size).then(|| value.assume_init())
    }
}

/// The parent of a process, and how it was started.
fn parameters(process: RawHandle) -> Option<(i32, Parameters)> {
    /// Where the environment block of a 64-bit process has the address of the parameters.
    const PARAMETERS: usize = 0x20;
    let mut basics = Basics { status: 0, environment: 0, affinity: 0, priority: 0, process: 0, parent: 0 };
    let size = size_of::<Basics>() as u32;
    // SAFETY: the size tells how much may be written.
    let status =
        unsafe { NtQueryInformationProcess(process, 0, (&raw mut basics).cast(), size, std::ptr::null_mut()) };
    if status < 0 || basics.environment == 0 {
        return None;
    }
    let address = read_memory::<usize>(process, basics.environment + PARAMETERS)?;
    Some((basics.parent as i32, read_memory(process, address)?))
}

fn text(process: RawHandle, text: Text) -> Option<Vec<u16>> {
    let mut letters = vec![0u16; text.bytes as usize / 2];
    let (size, mut read) = (letters.len() * 2, 0);
    // SAFETY: the size is that of the letters.
    let is_read = unsafe { ReadProcessMemory(process, text.start, letters.as_mut_ptr().cast(), size, &mut read) };
    (is_read != 0 && read == size).then_some(letters)
}

pub fn name(process: i32) -> Option<String> {
    Process::read(process).map(|process| process.name())
}

/// The command line a process was started with.
pub fn arguments(process: i32) -> Option<Vec<String>> {
    let handle = open(process, QUERY | READ_MEMORY)?;
    let (_, parameters) = parameters(handle.as_raw_handle())?;
    let mut line = text(handle.as_raw_handle(), parameters.command)?;
    if line.is_empty() {
        return None;
    }
    line.push(0);
    let mut count = 0;
    // SAFETY: Windows gives `count` texts that end in a zero, in one block that is freed after they are copied.
    unsafe {
        let words = CommandLineToArgvW(line.as_ptr(), &mut count);
        if words.is_null() {
            return None;
        }
        let copied = std::slice::from_raw_parts(words, count as usize).iter().map(|word| {
            let length = (0..).take_while(|at| *word.add(*at) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(*word, length))
        });
        let copied = copied.collect();
        LocalFree(words.cast());
        Some(copied)
    }
}

/// The folder a process is in.
pub fn folder(process: i32) -> Option<String> {
    if SILENT_SHELLS.contains(&name(process)?.as_str()) {
        return None;
    }
    let handle = open(process, QUERY | READ_MEMORY)?;
    let (_, parameters) = parameters(handle.as_raw_handle())?;
    let folder = String::from_utf16_lossy(&text(handle.as_raw_handle(), parameters.folder)?);
    // Windows ends every folder with a backslash, and only a drive needs it.
    let short = folder.trim_end_matches('\\');
    Some(if short.ends_with(':') { format!("{short}\\") } else { short.to_string() }).filter(|folder| !folder.is_empty())
}

/// A process to look at again later. Windows keeps how it ended for as long as this is held.
pub struct Watched(OwnedHandle);

impl Watched {
    pub fn new(process: i32) -> Option<Watched> {
        open(process, QUERY).map(Watched)
    }

    /// None while it runs, and then whether it failed.
    pub fn has_failed(&self) -> Option<bool> {
        let mut code = STILL_RUNNING;
        // SAFETY: the handle is open, and the code has room.
        unsafe { GetExitCodeProcess(self.0.as_raw_handle(), &mut code) };
        (code != STILL_RUNNING).then_some(code != 0)
    }
}

pub fn end(process: i32) {
    if let Some(handle) = open(process, TERMINATE) {
        // SAFETY: the handle is open. This fails only when the process has already ended.
        unsafe { TerminateProcess(handle.as_raw_handle(), 1) };
    }
}
