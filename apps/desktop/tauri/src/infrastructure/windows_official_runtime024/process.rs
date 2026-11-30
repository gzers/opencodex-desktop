use crate::client_home::client_home;

use super::{
    paths::{create_private_directory, identity, observed_image_identity, validate, wide},
    security::{
        check, current_identity, denied, process_identity, verify_private_job, PrivateDescriptor,
    },
    FileIdentity, PinnedDirectory, TokenIdentity,
};
use std::{
    collections::{BTreeMap, HashMap},
    ffi::{OsStr, OsString},
    fs::{File, OpenOptions},
    io,
    mem::size_of,
    os::windows::{
        ffi::OsStrExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{
        DuplicateHandle, DUPLICATE_SAME_ACCESS, ERROR_NO_MORE_FILES, FILETIME, HANDLE,
        INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
    },
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
        JobObjects::{
            CreateJobObjectW, IsProcessInJob, JobObjectBasicAccountingInformation,
            JobObjectBasicProcessIdList, JobObjectExtendedLimitInformation,
            QueryInformationJobObject, TerminateJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        },
        Threading::{
            CreateProcessW, DeleteProcThreadAttributeList, GetCurrentProcess, GetExitCodeProcess,
            GetProcessId, GetProcessTimes, InitializeProcThreadAttributeList, OpenProcess,
            QueryFullProcessImageNameW, ResumeThread, TerminateProcess, UpdateProcThreadAttribute,
            WaitForSingleObject, CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT,
            EXTENDED_STARTUPINFO_PRESENT, PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION,
            PROCESS_SYNCHRONIZE, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST,
            STARTF_USESTDHANDLES, STARTUPINFOEXW,
        },
    },
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProcessIdentity {
    pub pid: u32,
    pub creation_filetime: u64,
    pub token: TokenIdentity,
    pub executable: PathBuf,
    pub executable_id: FileIdentity,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProcessState {
    Running,
    Exited { code: u32 },
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RootBinding {
    pub process: ProcessIdentity,
    pub home: PathBuf,
    pub home_id: FileIdentity,
    pub executable_id: FileIdentity,
}
#[derive(Clone, Debug)]
pub struct FamilyState {
    pub root: ProcessState,
    #[allow(
        dead_code,
        reason = "native lifecycle diagnostics report original Job accounting"
    )]
    pub total_processes: u32,
    pub active_processes: u32,
    pub active_members: Vec<ProcessIdentity>,
    pub retained_members: Vec<(ProcessIdentity, ProcessState)>,
}
impl FamilyState {
    pub fn complete_exit_with_code(&self, code: u32) -> bool {
        self.root == (ProcessState::Exited { code }) && self.complete_exit()
    }

    pub fn complete_exit(&self) -> bool {
        matches!(self.root, ProcessState::Exited { .. })
            && self.active_processes == 0
            && self.active_members.is_empty()
            && self
                .retained_members
                .iter()
                .all(|(_, s)| matches!(s, ProcessState::Exited { .. }))
    }
}
/// This fact is deliberately distinct from a normal exit observation.
#[derive(Clone, Debug)]
#[allow(
    dead_code,
    reason = "forced cleanup evidence belongs to the native test fixtures"
)]
pub struct ForcedCleanup {
    pub forced: bool,
    pub final_state: FamilyState,
}

/// Explicit already-admitted inputs. The shared caller selects the executable,
/// verifies package hashes and supplies a minimal environment. No process/global
/// user environment is inherited. HOME/USERPROFILE use the OS profile; only
/// OPENCODEX_HOME is pinned as the private instance directory.
pub struct LaunchSpec<'a> {
    pub executable: &'a Path,
    pub arguments: &'a [OsString],
    pub working_directory: &'a Path,
    pub user_profile: &'a Path,
    pub opencodex_home: &'a Path,
    pub environment: &'a BTreeMap<OsString, OsString>,
    pub stdout: &'a File,
    pub stderr: &'a File,
}

/// Only `NotCreated` permits the caller to consider rolling back launch intent.
/// Forced cleanup never changes a successful CreateProcessW into NotCreated.
#[derive(Debug)]
pub enum CreateSuspendedError {
    NotCreated(io::Error),
    CreatedButUnverified {
        pid: u32,
        admission: io::Error,
        cleanup: io::Result<ProcessState>,
    },
}

impl From<io::Error> for CreateSuspendedError {
    fn from(error: io::Error) -> Self {
        Self::NotCreated(error)
    }
}

fn creation_timeout() -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        "suspended creation deadline elapsed",
    )
}

fn reject_created_process(
    process: &OwnedHandle,
    pid: u32,
    admission: io::Error,
    deadline: Instant,
) -> CreateSuspendedError {
    let cleanup = (|| {
        let current = state(process.as_raw_handle())?;
        if matches!(current, ProcessState::Exited { .. }) {
            return Ok(current);
        }
        check(unsafe { TerminateProcess(process.as_raw_handle(), 241) })?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        let wait = remaining.as_millis().min(u128::from(u32::MAX - 1)) as u32;
        match unsafe { WaitForSingleObject(process.as_raw_handle(), wait) } {
            WAIT_OBJECT_0 => state(process.as_raw_handle()),
            WAIT_TIMEOUT => Err(creation_timeout()),
            _ => Err(io::Error::last_os_error()),
        }
    })();
    CreateSuspendedError::CreatedButUnverified {
        pid,
        admission,
        cleanup,
    }
}

#[path = "command.rs"]
mod command;
#[path = "process_monitor.rs"]
mod monitor;
pub use command::CommandEvidence;
fn image_identity(file: &File, path: &Path) -> io::Result<FileIdentity> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
    }
    let mut buffer = vec![0u16; 32768];
    let n = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) };
    if n == 0 || n as usize >= buffer.len() {
        return Err(io::Error::last_os_error());
    }
    let system = PathBuf::from(
        String::from_utf16(&buffer[..n as usize])
            .map_err(|_| denied("invalid Windows system path"))?,
    );
    let key = |p: &Path| {
        let raw = p
            .to_string_lossy()
            .replace(char::from(47), &char::from(92).to_string());
        let prefix: String = [92u8, 92, 63, 92].into_iter().map(char::from).collect();
        raw.strip_prefix(&prefix).unwrap_or(&raw).to_lowercase()
    };
    if !key(path).starts_with(&(key(&system) + &char::from(92).to_string())) {
        return identity(file, false);
    }
    // Observation only: original Job descendants may run Windows component-store
    // helpers. Their system-directory file identity may have hardlinks. This
    // does not admit them as the official service or relax package-image pins.
    let parent = PinnedDirectory::open(
        path.parent()
            .ok_or_else(|| denied("system image parent absent"))?,
    )?;
    parent.recheck()?;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, GetFileType, BY_HANDLE_FILE_INFORMATION, FILE_TYPE_DISK,
    };
    let mut i: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    check(unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut i) })?;
    if unsafe { GetFileType(file.as_raw_handle()) } != FILE_TYPE_DISK
        || i.dwFileAttributes & 0x410 != 0
    {
        return Err(denied("system console image has unknown file kind"));
    }
    Ok(FileIdentity {
        volume: i.dwVolumeSerialNumber,
        index: ((i.nFileIndexHigh as u64) << 32) | i.nFileIndexLow as u64,
    })
}
fn observe(h: HANDLE) -> io::Result<ProcessIdentity> {
    let mut c = FILETIME::default();
    let mut e = FILETIME::default();
    let mut k = FILETIME::default();
    let mut u = FILETIME::default();
    check(unsafe { GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) })?;
    let pid = unsafe { GetProcessId(h) };
    if pid == 0 {
        return Err(io::Error::last_os_error());
    }
    let executable = process_image_path(h)?;
    let image = open_image(&executable)?;
    let executable_id = image_identity(&image, &executable)?;
    Ok(ProcessIdentity {
        pid,
        creation_filetime: ((c.dwHighDateTime as u64) << 32) | c.dwLowDateTime as u64,
        token: process_identity(h)?,
        executable,
        executable_id,
    })
}

fn process_image_path(process: HANDLE) -> io::Result<PathBuf> {
    let mut buffer = vec![0u16; 32768];
    let mut len = buffer.len() as u32;
    check(unsafe { QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut len) })?;
    Ok(PathBuf::from(
        String::from_utf16(&buffer[..len as usize])
            .map_err(|_| denied("invalid process executable path"))?,
    ))
}

fn open_image(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .share_mode(1)
        .custom_flags(0x00200000)
        .open(path)
}
fn state(h: HANDLE) -> io::Result<ProcessState> {
    match unsafe { WaitForSingleObject(h, 0) } {
        WAIT_TIMEOUT => Ok(ProcessState::Running),
        WAIT_OBJECT_0 => {
            let mut code = 0;
            check(unsafe { GetExitCodeProcess(h, &mut code) })?;
            Ok(ProcessState::Exited { code })
        }
        _ => Err(io::Error::last_os_error()),
    }
}

/// A suspended launch can be visible in the process table before it writes a
/// record or opens a listener. Exclude a same-named process only after proving
/// its image lies outside the program root and differs from each selected file.
#[allow(dead_code, reason = "used by the Desktop lifecycle")]
pub fn require_images_idle(
    program: &PinnedDirectory,
    images: &[&Path],
    deadline: Instant,
) -> io::Result<()> {
    let check_deadline = || {
        if Instant::now() >= deadline {
            Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "process snapshot deadline",
            ))
        } else {
            Ok(())
        }
    };
    let images = images
        .iter()
        .map(|path| {
            check_deadline()?;
            let file = open_image(path)?;
            let name = path
                .file_name()
                .and_then(OsStr::to_str)
                .ok_or_else(|| denied("unknown selected image name"))?;
            Ok((name, identity(&file, false)?, file))
        })
        .collect::<io::Result<Vec<_>>>()?;
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    check(unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) })?;
    loop {
        check_deadline()?;
        let len = entry
            .szExeFile
            .iter()
            .position(|unit| *unit == 0)
            .ok_or_else(|| denied("unterminated process snapshot image"))?;
        let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
        if images
            .iter()
            .any(|(candidate, _, _)| candidate.eq_ignore_ascii_case(&name))
        {
            let raw = unsafe {
                OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                    0,
                    entry.th32ProcessID,
                )
            };
            if raw.is_null() {
                let error = io::Error::last_os_error();
                #[cfg(test)]
                eprintln!(
                    "runtime process snapshot: OpenProcess({name}, {}): {error:?}",
                    entry.th32ProcessID
                );
                return Err(error);
            }
            let process = unsafe { OwnedHandle::from_raw_handle(raw) };
            if state(process.as_raw_handle())? == ProcessState::Running {
                let verify_outside_program = || {
                    let handle = process.as_raw_handle();
                    let actual = process_image_path(handle)?;
                    if unsafe { GetProcessId(handle) } != entry.th32ProcessID
                        || actual
                            .file_name()
                            .and_then(OsStr::to_str)
                            .is_none_or(|actual_name| !actual_name.eq_ignore_ascii_case(&name))
                    {
                        return Err(denied("ambiguous runtime process identity"));
                    }
                    let parent = PinnedDirectory::open(
                        actual
                            .parent()
                            .ok_or_else(|| denied("image parent absent"))?,
                    )?;
                    let file = open_image(&actual)?;
                    let id = observed_image_identity(&file)?;
                    if parent.is_within(program)?
                        || images.iter().any(|(_, selected, _)| *selected == id)
                    {
                        return Err(denied("active or ambiguous selected runtime process"));
                    }
                    Ok(())
                };
                verify_outside_program().inspect_err(|_error| {
                    #[cfg(test)]
                    eprintln!(
                        "runtime process snapshot: verify image({name}, {}): {_error:?}",
                        entry.th32ProcessID
                    );
                })?;
            }
        }
        if unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) } == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_NO_MORE_FILES as i32) {
                return Err(error);
            }
            return check_deadline();
        }
    }
}
fn duplicate(file: &File) -> io::Result<OwnedHandle> {
    let mut h = ptr::null_mut();
    check(unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            file.as_raw_handle(),
            GetCurrentProcess(),
            &mut h,
            0,
            1,
            DUPLICATE_SAME_ACCESS,
        )
    })?;
    Ok(unsafe { OwnedHandle::from_raw_handle(h) })
}
fn quote(arg: &OsStr, out: &mut Vec<u16>) -> io::Result<()> {
    let s: Vec<u16> = arg.encode_wide().collect();
    if s.contains(&0) {
        return Err(denied("nul argument"));
    }
    out.push(34);
    let mut slash = 0;
    for c in s {
        if c == 92 {
            slash += 1;
            continue;
        }
        if c == 34 {
            out.extend(std::iter::repeat_n(92, slash * 2 + 1));
        } else {
            out.extend(std::iter::repeat_n(92, slash));
        }
        slash = 0;
        out.push(c);
    }
    out.extend(std::iter::repeat_n(92, slash * 2));
    out.push(34);
    Ok(())
}
fn environment(
    input: &BTreeMap<OsString, OsString>,
    user_profile: &Path,
    opencodex_home: &Path,
    client_home: &Path,
) -> io::Result<Vec<u16>> {
    let mut pairs = BTreeMap::new();
    for (k, v) in input {
        let key = k
            .to_str()
            .ok_or_else(|| denied("environment key must be Unicode"))?;
        if key.is_empty() || key.contains(['=', '\0']) || v.encode_wide().any(|x| x == 0) {
            return Err(denied("invalid environment pair"));
        }
        let normalized = key.to_uppercase();
        if pairs.insert(normalized, (k.clone(), v.clone())).is_some() {
            return Err(denied("case-duplicate environment key"));
        }
    }
    for (name, path) in [
        ("HOME", user_profile),
        ("USERPROFILE", user_profile),
        ("OPENCODEX_HOME", opencodex_home),
        ("CODEX_HOME", client_home),
    ] {
        pairs.insert(name.into(), (name.into(), path.as_os_str().to_owned()));
    }
    let mut out = Vec::new();
    for (_, (k, v)) in pairs {
        out.extend(k.encode_wide());
        out.push(61);
        out.extend(v.encode_wide());
        out.push(0);
    }
    out.push(0);
    if out.len() > 32767 {
        return Err(denied("environment exceeds bound"));
    }
    Ok(out)
}
struct Attributes<'a> {
    storage: Vec<usize>,
    initialized: bool,
    _values: std::marker::PhantomData<&'a [HANDLE]>,
}
impl<'a> Attributes<'a> {
    fn new(handles: &'a [HANDLE], jobs: &'a [HANDLE]) -> io::Result<Self> {
        let mut size = 0;
        unsafe {
            InitializeProcThreadAttributeList(ptr::null_mut(), 2, 0, &mut size);
        }
        if size == 0 || size > 65536 {
            return Err(denied("attribute list size unavailable"));
        }
        let mut this = Self {
            storage: vec![0; size.div_ceil(size_of::<usize>())],
            initialized: false,
            _values: std::marker::PhantomData,
        };
        check(unsafe { InitializeProcThreadAttributeList(this.raw(), 2, 0, &mut size) })?;
        this.initialized = true;
        for (attribute, values) in [
            (PROC_THREAD_ATTRIBUTE_HANDLE_LIST, handles),
            (PROC_THREAD_ATTRIBUTE_JOB_LIST, jobs),
        ] {
            check(unsafe {
                UpdateProcThreadAttribute(
                    this.raw(),
                    0,
                    attribute as usize,
                    values.as_ptr().cast(),
                    std::mem::size_of_val(values),
                    ptr::null_mut(),
                    ptr::null(),
                )
            })?;
        }
        Ok(this)
    }
    fn raw(&mut self) -> *mut std::ffi::c_void {
        self.storage.as_mut_ptr().cast()
    }
}
impl Drop for Attributes<'_> {
    fn drop(&mut self) {
        if self.initialized {
            unsafe {
                DeleteProcThreadAttributeList(self.raw());
            }
        }
    }
}

/// Owns the original handles and anonymous no-breakaway Job. Drop never silently
/// force-stops a running service. Callers must retain this owner through normal
/// Stop observation or explicitly request separately reported owned cleanup.
pub struct OwnedRuntime {
    monitor: monitor::Monitor,
    process: OwnedHandle,
    thread: Option<OwnedHandle>,
    job: OwnedHandle,
    binding: RootBinding,
    home: PinnedDirectory,
    client_home: PinnedDirectory,
    _program_parent: PinnedDirectory,
    _cwd: PinnedDirectory,
    _executable: File,
    members: HashMap<u32, (OwnedHandle, ProcessIdentity)>,
    commands: HashMap<u32, Result<CommandEvidence, String>>,
    resumed: bool,
    restart_exit_claimed: bool,
    pending_launch: Option<super::registration::PendingLaunch>,
}
impl OwnedRuntime {
    #[cfg(test)]
    pub fn create_suspended(
        spec: LaunchSpec<'_>,
        deadline: Instant,
    ) -> Result<Self, CreateSuspendedError> {
        Self::create_suspended_inner(spec, None, deadline)
    }

    pub(super) fn create_registered_suspended(
        spec: LaunchSpec<'_>,
        launch: super::registration::PendingLaunch,
        deadline: Instant,
    ) -> Result<Self, super::registration::RegisteredCreationError> {
        match Self::create_suspended_inner(spec, Some(&launch), deadline) {
            Ok(mut runtime) => {
                runtime.pending_launch = Some(launch);
                Ok(runtime)
            }
            Err(error) => Err(
                super::registration::RegisteredCreationError::from_creation_failure(launch, error),
            ),
        }
    }

    pub(super) fn pending_launch(&self) -> Option<&super::registration::PendingLaunch> {
        self.pending_launch.as_ref()
    }

    fn create_suspended_inner(
        spec: LaunchSpec<'_>,
        pending_launch: Option<&super::registration::PendingLaunch>,
        deadline: Instant,
    ) -> Result<Self, CreateSuspendedError> {
        if Instant::now() >= deadline {
            return Err(creation_timeout().into());
        }
        validate(spec.executable)?;
        let program_parent = PinnedDirectory::open(
            spec.executable
                .parent()
                .ok_or_else(|| denied("program parent required"))?,
        )?;
        let cwd = PinnedDirectory::open(spec.working_directory)?;
        validate(spec.user_profile)?;
        let home = PinnedDirectory::open_private(spec.opencodex_home)?;
        if pending_launch.is_some_and(|launch| launch.home_id() != home.identity()) {
            return Err(denied("launch HOME differs from registration").into());
        }
        let path = client_home(home.path());
        let client_home = match PinnedDirectory::open_private(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                match create_private_directory(&path) {
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                        PinnedDirectory::open_private(&path)?
                    }
                    result => result?,
                }
            }
            result => result?,
        };
        let current = current_identity()?;
        let exe = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .custom_flags(0x00200000)
            .open(spec.executable)?;
        let executable_id = identity(&exe, false)?;
        let sd = PrivateDescriptor::new(&current.sid, false)?;
        let sa = sd.attributes();
        let raw = unsafe { CreateJobObjectW(&sa, ptr::null()) };
        if raw.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        let job = unsafe { OwnedHandle::from_raw_handle(raw) };
        verify_private_job(raw, &current.sid)?;
        let monitor = monitor::Monitor::new(&job)?;
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        check(unsafe {
            QueryInformationJobObject(
                raw,
                JobObjectExtendedLimitInformation,
                (&mut limits as *mut JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                ptr::null_mut(),
            )
        })?;
        if limits.BasicLimitInformation.LimitFlags & 0x1800 != 0 {
            return Err(denied("Job breakaway is not permitted").into());
        }
        let nul = File::open("NUL")?;
        let input = duplicate(&nul)?;
        let output = duplicate(spec.stdout)?;
        let error = duplicate(spec.stderr)?;
        let handles = [
            input.as_raw_handle(),
            output.as_raw_handle(),
            error.as_raw_handle(),
        ];
        // Set Job membership during creation, before another host could observe
        // a suspended child that has yet to be assigned to this Job.
        let jobs = [job.as_raw_handle()];
        let mut attrs = Attributes::new(&handles, &jobs)?;
        let mut si = STARTUPINFOEXW::default();
        si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        si.StartupInfo.hStdInput = handles[0];
        si.StartupInfo.hStdOutput = handles[1];
        si.StartupInfo.hStdError = handles[2];
        si.lpAttributeList = attrs.raw();
        let app = wide(spec.executable)?;
        let work = wide(spec.working_directory)?;
        let env = environment(
            spec.environment,
            spec.user_profile,
            home.path(),
            client_home.path(),
        )?;
        let mut cmd = Vec::new();
        quote(spec.executable.as_os_str(), &mut cmd)?;
        for arg in spec.arguments {
            cmd.push(32);
            quote(arg, &mut cmd)?;
        }
        cmd.push(0);
        if cmd.len() > 32767 {
            return Err(denied("command line exceeds bound").into());
        }
        if Instant::now() >= deadline {
            return Err(creation_timeout().into());
        }
        let mut pi = PROCESS_INFORMATION::default();
        check(unsafe {
            CreateProcessW(
                app.as_ptr(),
                cmd.as_mut_ptr(),
                ptr::null(),
                ptr::null(),
                1,
                CREATE_SUSPENDED
                    | CREATE_NO_WINDOW
                    | CREATE_UNICODE_ENVIRONMENT
                    | EXTENDED_STARTUPINFO_PRESENT,
                env.as_ptr().cast(),
                work.as_ptr(),
                &si.StartupInfo,
                &mut pi,
            )
        })?;
        let process = unsafe { OwnedHandle::from_raw_handle(pi.hProcess) };
        let thread = unsafe { OwnedHandle::from_raw_handle(pi.hThread) };
        let admission = (|| {
            let mut yes = 0;
            check(unsafe {
                IsProcessInJob(process.as_raw_handle(), job.as_raw_handle(), &mut yes)
            })?;
            if yes == 0 {
                return Err(denied("process absent from owned Job before resume"));
            }
            let fact = observe(process.as_raw_handle())?;
            if fact.pid != pi.dwProcessId
                || fact.token != current
                || state(process.as_raw_handle())? != ProcessState::Running
            {
                return Err(denied("new suspended process identity differs"));
            }
            let observed = OpenOptions::new()
                .read(true)
                .share_mode(1)
                .custom_flags(0x00200000)
                .open(&fact.executable)?;
            if identity(&observed, false)? != executable_id {
                return Err(denied(
                    "original process image differs from pinned executable",
                ));
            }
            home.recheck()?;
            if Instant::now() >= deadline {
                return Err(creation_timeout());
            }
            Ok(fact)
        })();
        let fact = match admission {
            Ok(f) => f,
            Err(e) => {
                return Err(reject_created_process(
                    &process,
                    pi.dwProcessId,
                    e,
                    deadline,
                ));
            }
        };
        Ok(Self {
            process,
            monitor,
            thread: Some(thread),
            job,
            binding: RootBinding {
                process: fact,
                home: spec.opencodex_home.into(),
                home_id: home.identity(),
                executable_id,
            },
            home,
            client_home,
            _program_parent: program_parent,
            _cwd: cwd,
            _executable: exe,
            members: HashMap::new(),
            commands: HashMap::new(),
            resumed: false,
            restart_exit_claimed: false,
            pending_launch: None,
        })
    }
    /// Facts only from a captured original member. Its parent must match a
    /// generation independently retained in the original Job handle history.
    #[allow(
        dead_code,
        reason = "standalone native proof verifies captured Job member lineage"
    )]
    pub fn captured_command(&mut self, pid: u32) -> io::Result<&CommandEvidence> {
        self.monitor.drain(&mut self.members, &mut self.commands)?;
        let child = &self
            .members
            .get(&pid)
            .ok_or_else(|| denied("no retained original child"))?
            .1;
        let evidence = self
            .commands
            .get(&pid)
            .ok_or_else(|| denied("native command capture missing"))?
            .as_ref()
            .map_err(|e| io::Error::other(format!("native command unavailable: {e}")))?;
        let parent = if evidence.parent.pid == self.binding.process.pid {
            &self.binding.process
        } else {
            &self
                .members
                .get(&evidence.parent.pid)
                .ok_or_else(|| denied("native parent handle history missing"))?
                .1
        };
        if parent != &evidence.parent || parent.creation_filetime > child.creation_filetime {
            return Err(denied("native parent generation differs from retained Job"));
        }
        Ok(evidence)
    }
    pub fn binding(&self) -> &RootBinding {
        &self.binding
    }

    pub(super) fn claim_restart_exit(&mut self) -> io::Result<()> {
        if std::mem::replace(&mut self.restart_exit_claimed, true) {
            return Err(denied("original restart exit already claimed"));
        }
        Ok(())
    }
    /// Re-observe only a member of this original Job, using its retained handle.
    /// An arbitrary PID or equal path spelling does not authorize adoption.
    pub fn verify_member_image(
        &mut self,
        pid: u32,
        expected: &Path,
    ) -> io::Result<ProcessIdentity> {
        let family = self.family_state()?;
        let original = family
            .active_members
            .iter()
            .find(|p| p.pid == pid)
            .ok_or_else(|| denied("service absent from original active Job"))?;
        let raw = if pid == self.binding.process.pid {
            self.process.as_raw_handle()
        } else {
            self.members
                .get(&pid)
                .ok_or_else(|| denied("member handle absent"))?
                .0
                .as_raw_handle()
        };
        if state(raw)? != ProcessState::Running || observe(raw)? != *original {
            return Err(denied("retained member generation changed"));
        }
        let open = |path: &Path| {
            OpenOptions::new()
                .read(true)
                .share_mode(1)
                .custom_flags(0x00200000)
                .open(path)
        };
        if image_identity(&open(&original.executable)?, &original.executable)?
            != image_identity(&open(expected)?, expected)?
        {
            return Err(denied("retained member image differs from current source"));
        }
        self.verify_binding(&self.binding)?;
        Ok(original.clone())
    }
    pub fn root_state(&self) -> io::Result<ProcessState> {
        state(self.process.as_raw_handle())
    }
    pub fn verify_binding(&self, expected: &RootBinding) -> io::Result<()> {
        if expected != &self.binding {
            return Err(denied(
                "runtime generation, HOME, SID or image binding differs",
            ));
        }
        self.home.recheck()?;
        if observe(self.process.as_raw_handle())? != self.binding.process {
            return Err(denied("original process facts changed"));
        }
        Ok(())
    }
    pub fn resume(&mut self) -> io::Result<()> {
        if self.resumed {
            return Err(denied("runtime was already resumed"));
        }
        self.verify_binding(&self.binding)?;
        self.monitor.start(self.binding.process.clone())?;
        let h = self
            .thread
            .as_ref()
            .ok_or_else(|| denied("missing primary thread"))?;
        self.client_home.recheck()?;
        let n = unsafe { ResumeThread(h.as_raw_handle()) };
        if n != 1 {
            return Err(if n == u32::MAX {
                io::Error::last_os_error()
            } else {
                denied("unexpected primary-thread suspension count")
            });
        }
        self.resumed = true;
        self.thread.take();
        Ok(())
    }
    fn member_ids(&self) -> io::Result<Vec<u32>> {
        #[repr(C)]
        struct Ids {
            assigned: u32,
            listed: u32,
            ids: [usize; 4096],
        }
        let mut b = Box::new(Ids {
            assigned: 0,
            listed: 0,
            ids: [0; 4096],
        });
        check(unsafe {
            QueryInformationJobObject(
                self.job.as_raw_handle(),
                JobObjectBasicProcessIdList,
                (&mut *b as *mut Ids).cast(),
                size_of::<Ids>() as u32,
                ptr::null_mut(),
            )
        })?;
        if b.assigned != b.listed || b.listed as usize > b.ids.len() {
            return Err(denied("incomplete owned Job member list"));
        }
        b.ids[..b.listed as usize]
            .iter()
            .map(|&n| u32::try_from(n).map_err(|_| denied("invalid Job PID")))
            .collect()
    }
    pub fn family_state(&mut self) -> io::Result<FamilyState> {
        self.monitor.drain(&mut self.members, &mut self.commands)?;
        let ids = self.member_ids()?;
        let mut active = Vec::new();
        for id in ids {
            if id == self.binding.process.pid {
                active.push(self.binding.process.clone());
                continue;
            }
            if let Some((h, _)) = self.members.get(&id) {
                if matches!(state(h.as_raw_handle())?, ProcessState::Exited { .. }) {
                    // An exit can occur after the bounded active PID list was
                    // read. Never replace/adopt a handle for the same PID; retry
                    // inside the original deadline until accounting reconciles.
                    return Err(io::Error::new(
                        io::ErrorKind::WouldBlock,
                        "Job active list contains an already retained exited generation",
                    ));
                }
            }
            if !self.members.contains_key(&id) {
                let raw = unsafe {
                    OpenProcess(
                        PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                        0,
                        id,
                    )
                };
                if raw.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let h = unsafe { OwnedHandle::from_raw_handle(raw) };
                let mut yes = 0;
                check(unsafe { IsProcessInJob(raw, self.job.as_raw_handle(), &mut yes) })?;
                if yes == 0 {
                    return Err(denied(
                        "listed PID generation no longer belongs to owned Job",
                    ));
                }
                let fact = observe(raw)?;
                if fact.token.sid != self.binding.process.token.sid
                    || fact.creation_filetime < self.binding.process.creation_filetime
                {
                    return Err(denied("owned descendant identity differs"));
                }
                self.members.insert(id, (h, fact));
            }
            active.push(self.members[&id].1.clone());
        }
        let mut accounting = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        check(unsafe {
            QueryInformationJobObject(
                self.job.as_raw_handle(),
                JobObjectBasicAccountingInformation,
                (&mut accounting as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
                size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                ptr::null_mut(),
            )
        })?;
        if accounting.ActiveProcesses != active.len() as u32 {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "owned Job changed across bounded snapshot",
            ));
        }
        self.monitor.drain(&mut self.members, &mut self.commands)?;
        if self.resumed && accounting.TotalProcesses as usize != self.members.len() + 1 {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Job completion history has not reconciled with total process accounting",
            ));
        }
        let retained = self
            .members
            .values()
            .map(|(h, f)| Ok((f.clone(), state(h.as_raw_handle())?)))
            .collect::<io::Result<_>>()?;
        Ok(FamilyState {
            root: self.root_state()?,
            total_processes: accounting.TotalProcesses,
            active_processes: accounting.ActiveProcesses,
            active_members: active,
            retained_members: retained,
        })
    }
    /// Observes only. No signals, HTTP, PID killing, timeout extension or forced fallback.
    pub fn wait_normal_exit(&mut self, deadline: Instant) -> io::Result<FamilyState> {
        loop {
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "original observation deadline elapsed",
                ));
            }
            let fact = self.family_state();
            match fact {
                Ok(s) if s.complete_exit() && Instant::now() < deadline => return Ok(s),
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e),
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "original process or owned Job is not completely exited",
                ));
            }
            std::thread::sleep(
                Duration::from_millis(5).min(deadline.saturating_duration_since(Instant::now())),
            );
        }
    }
    /// Explicit failure cleanup for the exclusively retained owned Job. Its return
    /// type cannot be mistaken for a successful normal stop by this module.
    #[allow(
        dead_code,
        reason = "native test fixtures clean up their own retained Jobs"
    )]
    pub fn force_owned_cleanup(&mut self, deadline: Instant) -> io::Result<ForcedCleanup> {
        check(unsafe { TerminateJobObject(self.job.as_raw_handle(), 242) })?;
        // Failure cleanup may follow an incomplete completion-port capture.
        // Exact original Job empty is sufficient to clean its test identity,
        // never to assert historical normal exit or produce a Stop proof.
        loop {
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "forced owned cleanup deadline elapsed",
                ));
            }
            let mut accounting = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
            check(unsafe {
                QueryInformationJobObject(
                    self.job.as_raw_handle(),
                    JobObjectBasicAccountingInformation,
                    (&mut accounting as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
                    size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                    ptr::null_mut(),
                )
            })?;
            let root = self.root_state()?;
            let retained = self
                .members
                .values()
                .map(|(h, f)| Ok((f.clone(), state(h.as_raw_handle())?)))
                .collect::<io::Result<Vec<_>>>()?;
            if accounting.ActiveProcesses == 0
                && self.member_ids()?.is_empty()
                && matches!(root, ProcessState::Exited { .. })
                && retained
                    .iter()
                    .all(|(_, s)| matches!(s, ProcessState::Exited { .. }))
            {
                return Ok(ForcedCleanup {
                    forced: true,
                    final_state: FamilyState {
                        root,
                        total_processes: accounting.TotalProcesses,
                        active_processes: 0,
                        active_members: vec![],
                        retained_members: retained,
                    },
                });
            }
            std::thread::sleep(
                Duration::from_millis(5).min(deadline.saturating_duration_since(Instant::now())),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn team88_process_joins_job_at_suspended_creation() {
        let profile = std::env::var_os("USERPROFILE").expect("current Windows Profile");
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            Path::new(&profile).join(format!("ocxd024-team88-job-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&root).expect("fresh Profile fixture root");
        eprintln!("fixture root: {}", root.display());
        let system = std::env::var_os("SystemRoot").unwrap();
        let executable = root.join("whoami.exe");
        std::fs::copy(Path::new(&system).join("System32/whoami.exe"), &executable).unwrap();
        let home = root.join("home");
        create_private_directory(&home).unwrap();
        let stdout_path = root.join("stdout.log");
        let stdout = File::create(&stdout_path).unwrap();
        let stderr_path = root.join("stderr.log");
        let stderr = File::create(&stderr_path).unwrap();
        let arguments = ["/user".into(), "/fo".into(), "csv".into(), "/nh".into()];
        let environment = BTreeMap::from([("SystemRoot".into(), system)]);
        let spec = || LaunchSpec {
            executable: &executable,
            arguments: &arguments,
            working_directory: &root,
            user_profile: &root,
            opencodex_home: &home,
            environment: &environment,
            stdout: &stdout,
            stderr: &stderr,
        };
        use super::super::registration::{
            RegisteredCreationError, Registration, RegistrationState,
        };
        let data = create_private_directory(&root.join("desktop")).unwrap();
        let program = PinnedDirectory::open(&root).unwrap();
        let registered_path = root.join("registered-home");
        let deadline = Instant::now() + Duration::from_secs(30);
        let registered_home =
            Registration::provision_home(&data, &registered_path, &program, deadline).unwrap();
        let mut registration =
            Registration::open(&data, &registered_home, &program, deadline).unwrap();
        let launch = registration
            .begin(RegistrationState::Fresh, deadline)
            .unwrap();
        let mut rejected = OwnedRuntime::create_suspended_inner(
            LaunchSpec {
                opencodex_home: &registered_path,
                ..spec()
            },
            Some(&launch),
            deadline,
        )
        .expect("create suspended fixture for admission failure cleanup");
        let rejected_pid = rejected.binding().process.pid;
        let admission_error = denied("fixture admission rejected");
        let result = reject_created_process(
            &rejected.process,
            rejected_pid,
            admission_error,
            Instant::now() + Duration::from_secs(3),
        );
        if rejected.root_state().unwrap() == ProcessState::Running {
            rejected
                .force_owned_cleanup(Instant::now() + Duration::from_secs(3))
                .unwrap();
        }
        assert!(matches!(
            RegisteredCreationError::from_creation_failure(launch, result),
            RegisteredCreationError::CreatedButUnverified {
                pid,
                admission,
                cleanup: Ok(ProcessState::Exited { code: 241 }),
            } if pid == rejected_pid && admission.to_string() == "fixture admission rejected"
        ));
        assert_eq!(stdout.metadata().unwrap().len(), 0);
        drop(rejected);
        drop(registration);
        assert_eq!(
            Registration::observe(&data, &registered_home, &program, deadline).unwrap(),
            RegistrationState::Pending(1)
        );
        eprintln!("fixture pid={rejected_pid} forced exit 241; registration remains Pending(1)");
        drop(registered_home);
        drop(program);
        drop(data);

        let mut runtime =
            OwnedRuntime::create_suspended(spec(), Instant::now() + Duration::from_secs(30))
                .expect("create suspended fixture already assigned to the Job");
        let pid = runtime.binding().process.pid;
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            assert_eq!(runtime.member_ids().unwrap(), [pid]);
            assert_eq!(runtime.root_state().unwrap(), ProcessState::Running);
            assert_eq!(stdout.metadata().unwrap().len(), 0);
            eprintln!("suspended fixture pid={pid}; original Job members=[{pid}]");
            runtime.resume().unwrap();
            let exited = runtime
                .wait_normal_exit(Instant::now() + Duration::from_secs(3))
                .unwrap();
            assert_eq!(
                exited.root,
                ProcessState::Exited { code: 0 },
                "fixture stderr: {:?}",
                std::fs::read_to_string(&stderr_path)
            );
            assert!(exited.complete_exit());
            let stdout = std::fs::read(&stdout_path).unwrap();
            let sid_field = format!(",\"{}\"", runtime.binding().process.token.sid);
            assert!(String::from_utf8_lossy(&stdout)
                .trim_end()
                .ends_with(&sid_field));
            eprintln!("fixture pid={pid} exited 0; Job empty; stdout verified");
        }));
        if let Err(error) = outcome {
            let cleanup = runtime.force_owned_cleanup(Instant::now() + Duration::from_secs(3));
            eprintln!("fixture pid={pid} forced cleanup: {cleanup:?}");
            std::panic::resume_unwind(error);
        }
        drop(runtime);
        drop(stdout);
        drop(stderr);
        std::fs::remove_dir_all(&root).expect("remove the fixture directory");
        assert!(!root.exists());
        eprintln!("fixture removed: {}", root.display());
    }
}
