#[cfg(target_os = "linux")]
pub fn memory(most: u64) {
    let set = |what, most: u64| {
        let limit = libc::rlimit64 {
            rlim_cur: most,
            rlim_max: most,
        };
        unsafe { libc::setrlimit64(what, &limit) };
    };
    set(libc::RLIMIT_AS, most);
    set(libc::RLIMIT_CORE, 0);
}

#[cfg(all(unix, not(target_os = "linux")))]
pub fn memory(most: u64) {
    use std::time::Duration;

    const LOOK: Duration = Duration::from_millis(20);
    const TOO_MUCH: i32 = 5;
    let unit = if cfg!(target_vendor = "apple") {
        1
    } else {
        1024
    };
    let used = move || {
        let mut usage = std::mem::MaybeUninit::<libc::rusage>::zeroed();
        let got = unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) };
        let peak = unsafe { usage.assume_init() }.ru_maxrss;
        (got == 0).then(|| u64::try_from(peak).unwrap_or(0) * unit)
    };
    std::thread::spawn(move || loop {
        if used().is_some_and(|used| used > most) {
            std::process::exit(TOO_MUCH);
        }
        std::thread::sleep(LOOK);
    });
}

#[cfg(windows)]
pub fn memory(most: u64) {
    use windows::core::PCWSTR;
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
    };
    use windows::Win32::System::Threading::GetCurrentProcess;

    let mut limit = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limit.BasicLimitInformation.LimitFlags =
        JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
    limit.ProcessMemoryLimit = usize::try_from(most).unwrap_or(usize::MAX);
    unsafe {
        let Ok(job) = CreateJobObjectW(None, PCWSTR::null()) else {
            return;
        };
        let _ = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            std::ptr::from_ref(&limit).cast(),
            size_of_val(&limit) as u32,
        );
        let _ = AssignProcessToJobObject(job, GetCurrentProcess());
    }
}
