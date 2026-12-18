//! Control-side ownership of a Windows compiler process tree. The root is
//! assigned while suspended. The last Job handle terminates remaining work.

use std::{
    ffi::{c_void, OsStr, OsString},
    io,
    mem::{size_of, zeroed},
    num::NonZeroU32,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle},
    },
    path::Path,
    ptr::{null, null_mut},
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CREATE_SUSPENDED: u32 = 0x4;
const JOB_BASIC_ACCOUNTING: u32 = 1;
const JOB_PROCESS_ID_LIST: u32 = 3;
const JOB_EXTENDED_LIMIT: u32 = 9;
const LIMIT_ACTIVE_PROCESS: u32 = 0x8;
const LIMIT_KILL_ON_CLOSE: u32 = 0x2000;
const WAIT_SIGNALED: u32 = 0;
const WAIT_TIMEOUT: u32 = 258;

#[repr(C)]
struct StartupInfo {
    size: u32,
    reserved: *mut u16,
    desktop: *mut u16,
    title: *mut u16,
    x: u32,
    y: u32,
    x_size: u32,
    y_size: u32,
    columns: u32,
    rows: u32,
    fill: u32,
    flags: u32,
    show: u16,
    reserved_size: u16,
    reserved_bytes: *mut u8,
    stdin: RawHandle,
    stdout: RawHandle,
    stderr: RawHandle,
}

#[repr(C)]
struct ProcessInformation {
    process: RawHandle,
    thread: RawHandle,
    process_id: u32,
    thread_id: u32,
}

#[repr(C)]
struct BasicLimits {
    process_time: i64,
    job_time: i64,
    flags: u32,
    min_working_set: usize,
    max_working_set: usize,
    active_process_limit: u32,
    affinity: usize,
    priority_class: u32,
    scheduling_class: u32,
}

#[repr(C)]
struct ExtendedLimits {
    basic: BasicLimits,
    io_counters: [u64; 6],
    process_memory_limit: usize,
    job_memory_limit: usize,
    peak_process_memory: usize,
    peak_job_memory: usize,
}

#[repr(C)]
struct Accounting {
    user_time: i64,
    kernel_time: i64,
    period_user_time: i64,
    period_kernel_time: i64,
    page_faults: u32,
    total_processes: u32,
    active_processes: u32,
    terminated_processes: u32,
}

const _: () = {
    assert!(size_of::<StartupInfo>() == 104);
    assert!(size_of::<ProcessInformation>() == 24);
    assert!(size_of::<ExtendedLimits>() == 144);
    assert!(size_of::<Accounting>() == 48);
};

#[link(name = "kernel32")]
extern "system" {
    fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> RawHandle;
    fn SetInformationJobObject(job: RawHandle, class: u32, data: *const c_void, bytes: u32) -> i32;
    fn QueryInformationJobObject(
        job: RawHandle,
        class: u32,
        data: *mut c_void,
        bytes: u32,
        used: *mut u32,
    ) -> i32;
    fn TerminateJobObject(job: RawHandle, code: u32) -> i32;
    fn AssignProcessToJobObject(job: RawHandle, process: RawHandle) -> i32;
    fn IsProcessInJob(process: RawHandle, job: RawHandle, member: *mut i32) -> i32;
    fn GetCurrentProcess() -> RawHandle;
    fn TerminateProcess(process: RawHandle, code: u32) -> i32;
    fn ResumeThread(thread: RawHandle) -> u32;
    fn CreateProcessW(
        application: *const u16,
        args: *mut u16,
        process_attributes: *const c_void,
        thread_attributes: *const c_void,
        inherit_handles: i32,
        flags: u32,
        environment: *const c_void,
        directory: *const u16,
        startup: *const StartupInfo,
        result: *mut ProcessInformation,
    ) -> i32;
    fn GetExitCodeProcess(process: RawHandle, code: *mut u32) -> i32;
    fn WaitForSingleObject(handle: RawHandle, milliseconds: u32) -> u32;
}

fn checked(result: i32) -> io::Result<()> {
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn is_member(process: RawHandle, job: RawHandle) -> io::Result<bool> {
    let mut member = 0;
    checked(unsafe { IsProcessInJob(process, job, &mut member) })?;
    Ok(member != 0)
}

fn wide(value: &OsStr) -> io::Result<Vec<u16>> {
    let mut data: Vec<_> = value.encode_wide().collect();
    if data.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "embedded NUL in process argument",
        ));
    }
    data.push(0);
    Ok(data)
}

fn command_line(executable: &[u16], arguments: &[OsString]) -> io::Result<Vec<u16>> {
    const QUOTE: u16 = b'"' as u16;
    const SLASH: u16 = b'\\' as u16;
    if executable.contains(&QUOTE) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "quote in executable path",
        ));
    }
    let mut line = vec![QUOTE];
    line.extend_from_slice(&executable[..executable.len() - 1]);
    line.push(QUOTE);
    for arg in arguments {
        line.extend([b' ' as u16, QUOTE]);
        let mut slashes = 0;
        for character in arg.encode_wide() {
            match character {
                0 => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "embedded NUL in process argument",
                    ))
                }
                SLASH => slashes += 1,
                other => {
                    let count = if other == QUOTE {
                        slashes * 2 + 1
                    } else {
                        slashes
                    };
                    line.extend(std::iter::repeat_n(SLASH, count));
                    line.push(other);
                    slashes = 0;
                }
            }
        }
        line.extend(std::iter::repeat_n(SLASH, slashes * 2));
        line.push(QUOTE);
    }
    line.push(0);
    if line.len() > 32_767 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "process command line is too long",
        ));
    }
    Ok(line)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JobStatus {
    pub active_processes: u32,
    pub total_processes: u32,
    pub root_exit_code: Option<u32>,
}

/// The root result and the lifetime of its process tree are separate. A normal
/// build is ready for intake only after root success and a drained Job.
pub struct ProcessJob {
    job: OwnedHandle,
    root: OwnedHandle,
}

impl ProcessJob {
    /// Launch a trusted compiler or helper without shell expansion. The caller
    /// controls the inherited environment and the fresh output namespace.
    pub fn spawn(
        program: &Path,
        arguments: &[OsString],
        process_limit: NonZeroU32,
    ) -> io::Result<Self> {
        if !program.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "absolute executable path required",
            ));
        }
        let application = wide(program.as_os_str())?;
        let mut args = command_line(&application, arguments)?;
        let job = unsafe { CreateJobObjectW(null(), null()) };
        if job.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = unsafe { OwnedHandle::from_raw_handle(job) };
        if is_member(unsafe { GetCurrentProcess() }, job.as_raw_handle())? {
            return Err(io::Error::other(
                "new compiler Job already contains its supervisor",
            ));
        }
        // All unspecified numeric limits and pointers are zero.
        let mut limits: ExtendedLimits = unsafe { zeroed() };
        limits.basic.flags = LIMIT_ACTIVE_PROCESS | LIMIT_KILL_ON_CLOSE;
        limits.basic.active_process_limit = process_limit.get();
        checked(unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JOB_EXTENDED_LIMIT,
                (&limits as *const ExtendedLimits).cast(),
                size_of::<ExtendedLimits>() as u32,
            )
        })?;

        let mut startup: StartupInfo = unsafe { zeroed() };
        startup.size = size_of::<StartupInfo>() as u32;
        // No writable inherited handles or shell process is needed for the
        // qualified file-output compiler route.
        let mut info: ProcessInformation = unsafe { zeroed() };
        checked(unsafe {
            CreateProcessW(
                application.as_ptr(),
                args.as_mut_ptr(),
                null(),
                null(),
                0,
                CREATE_NO_WINDOW | CREATE_SUSPENDED,
                null(),
                null(),
                &startup,
                &mut info,
            )
        })?;
        let root = unsafe { OwnedHandle::from_raw_handle(info.process) };
        let primary_thread = unsafe { OwnedHandle::from_raw_handle(info.thread) };
        let admit = || -> io::Result<()> {
            checked(unsafe {
                AssignProcessToJobObject(job.as_raw_handle(), root.as_raw_handle())
            })?;
            if !is_member(root.as_raw_handle(), job.as_raw_handle())? {
                return Err(io::Error::other("compiler root does not belong to its Job"));
            }
            let previous_suspend_count = unsafe { ResumeThread(primary_thread.as_raw_handle()) };
            match previous_suspend_count {
                1 => Ok(()),
                u32::MAX => Err(io::Error::last_os_error()),
                count => Err(io::Error::other(format!(
                    "unexpected compiler suspend count {count}"
                ))),
            }
        };
        if let Err(error) = admit() {
            // The root may have failed assignment. Own and terminate that exact
            // process even if closing the Job cannot reach it.
            let cleanup = checked(unsafe { TerminateProcess(root.as_raw_handle(), 1) });
            return match cleanup {
                Ok(()) => Err(error),
                Err(cleanup) => Err(io::Error::other(format!(
                    "{error}; cannot terminate compiler root: {cleanup}"
                ))),
            };
        }
        Ok(Self { job, root })
    }

    /// Check whether another owned process root is a member of this Job.
    pub fn contains_root(&self, process: &Self) -> io::Result<bool> {
        is_member(process.root.as_raw_handle(), self.job.as_raw_handle())
    }

    /// A snapshot of the owned Job membership. If the tree grows between the
    /// sizing and readback calls, the caller can retry on the control side.
    pub fn member_process_ids(&self) -> io::Result<Vec<u32>> {
        let capacity = self.status()?.active_processes.max(1) as usize;
        let bytes = u32::try_from((capacity + 1) * size_of::<usize>())
            .map_err(|_| io::Error::other("Job member list is too large"))?;
        let mut list = vec![0usize; capacity + 1];
        checked(unsafe {
            QueryInformationJobObject(
                self.job.as_raw_handle(),
                JOB_PROCESS_ID_LIST,
                list.as_mut_ptr().cast(),
                bytes,
                null_mut(),
            )
        })?;
        // On Windows x64 the header is two DWORDs, followed by ULONG_PTR IDs.
        let count = list[0] >> 32;
        if count > capacity {
            return Err(io::Error::other("invalid Job member count"));
        }
        list[1..1 + count]
            .iter()
            .map(|&pid| u32::try_from(pid).map_err(|_| io::Error::other("invalid Job process ID")))
            .collect()
    }

    pub fn status(&self) -> io::Result<JobStatus> {
        let root_exit_code = match unsafe { WaitForSingleObject(self.root.as_raw_handle(), 0) } {
            WAIT_TIMEOUT => None,
            WAIT_SIGNALED => {
                let mut code = 0;
                checked(unsafe { GetExitCodeProcess(self.root.as_raw_handle(), &mut code) })?;
                Some(code)
            }
            _ => return Err(io::Error::last_os_error()),
        };
        let mut counts: Accounting = unsafe { zeroed() };
        checked(unsafe {
            QueryInformationJobObject(
                self.job.as_raw_handle(),
                JOB_BASIC_ACCOUNTING,
                (&mut counts as *mut Accounting).cast(),
                size_of::<Accounting>() as u32,
                null_mut(),
            )
        })?;
        Ok(JobStatus {
            active_processes: counts.active_processes,
            total_processes: counts.total_processes,
            root_exit_code,
        })
    }

    /// Request termination of this owned Job. Observe drainage with `status`.
    pub fn terminate(&self, code: u32) -> io::Result<()> {
        checked(unsafe { TerminateJobObject(self.job.as_raw_handle(), code) })
    }
}
