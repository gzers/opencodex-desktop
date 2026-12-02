use super::*;
use crate::{
    infrastructure::{
        hash, locking::TargetFileLock, runtime_executable::RuntimeExecutableProvider,
    },
    modules::process::ProcessRunner,
};

#[derive(Debug)]
struct ManagedFixture(PathBuf);

impl RuntimeExecutableProvider for ManagedFixture {
    fn executable(&self) -> Option<PathBuf> {
        None
    }

    fn managed_installation_root(&self) -> Option<PathBuf> {
        Some(self.0.clone())
    }
}

fn start_fixture(root: &Path) -> (ProcessCommand, crate::state::ProcessContext, PathBuf) {
    let data = root.join("data");
    let home = root.join("home");
    platform::create_private_dir_all(&data, 0o700).unwrap();
    fs::create_dir(&home).unwrap();
    let command = ProcessCommand::new(
        LifecycleAction::Start,
        root.join("missing-entry.exe"),
        platform::home_dir().unwrap(),
        home.clone(),
    );
    let context = crate::state::ProcessContext {
        runtime: Arc::new(ManagedFixture(root.join("program"))),
        working_directory: command.working_directory.clone(),
        opencodex_home: home,
    };
    (command, context, data)
}

#[test]
fn team88_slot_lookup_distinguishes_absence_exact_slot_and_root_conflicts() {
    let root = tempfile::tempdir().unwrap();
    let (_, context, _) = start_fixture(root.path());
    let same_root_provider: SharedRuntimeExecutable =
        Arc::new(ManagedFixture(root.path().join("PROGRAM")));
    let program_root = context.runtime.managed_installation_root().unwrap();
    let home = &context.opencodex_home;
    let lookup = |runtime: &SharedRuntimeExecutable, home: &Path| {
        let root = runtime.managed_installation_root().unwrap();
        let registry = OWNERS.get_or_init(Default::default).lock().unwrap();
        lookup_slot(&registry, runtime, &root, home)
    };

    assert!(matches!(
        lookup(&context.runtime, home),
        SlotLookup::NoMatchingSlot
    ));
    assert!(slot(&context.runtime, home, false).is_err());
    let entry = slot(&context.runtime, home, true).unwrap();
    assert!(same(&entry.root, &program_root));
    let SlotLookup::Matching(exact) = lookup(&context.runtime, home) else {
        panic!("exact provider and HOME lost their slot");
    };
    assert!(Arc::ptr_eq(&entry, &exact));
    let owner = exact.owner.try_lock().unwrap();
    assert!(owner.is_none());
    assert!(matches!(
        entry.owner.try_lock(),
        Err(std::sync::TryLockError::WouldBlock)
    ));

    let other_home = home.with_file_name("other-home");
    for (runtime, home) in [(&same_root_provider, home), (&context.runtime, &other_home)] {
        assert!(matches!(lookup(runtime, home), SlotLookup::ConflictingRoot));
        assert!(slot(runtime, home, false).is_err());
        assert!(slot(runtime, home, true).is_err());
    }
}

#[test]
fn wl2_actual_ocx_pid_blocks_both_teardown_and_stopped_readback() {
    let root = tempfile::tempdir().unwrap();
    assert!(runtime_records_absent(root.path()).is_ok());
    assert!(!root.path().join("opencodex.pid").exists());
    fs::write(root.path().join("ocx.pid"), b"12345").unwrap();
    assert!(runtime_records_absent(root.path()).is_err());
    fs::remove_file(root.path().join("ocx.pid")).unwrap();
    fs::create_dir(root.path().join("ocx.pid")).unwrap();
    assert!(runtime_records_absent(root.path()).is_err());
    fs::remove_dir(root.path().join("ocx.pid")).unwrap();
    fs::write(root.path().join("runtime-port.json"), b"{}").unwrap();
    assert!(runtime_records_absent(root.path()).is_err());
}
#[test]
fn team88_bound_home_pid_only_blocks_idle_and_start() {
    let root = tempfile::Builder::new()
        .prefix("ocxd024-team88-pid-")
        .tempdir_in(platform::home_dir().unwrap())
        .unwrap();
    let data = root.path().join("desktop");
    let home = root.path().join("opencodex/home");
    for dir in [&data, &home] {
        platform::create_private_dir_all(dir, 0o700).unwrap();
    }
    data_root::initialize(&data).unwrap();
    let binding = data_root::load_runtime_config(&data).unwrap();
    assert!(data_root::runtime_binding_matches(&binding, &data, &home));
    let command = ProcessCommand::new(
        LifecycleAction::Start,
        root.path().join("missing-entry.exe"),
        platform::home_dir().unwrap(),
        home.clone(),
    );
    let context = crate::state::ProcessContext {
        runtime: Arc::new(ManagedFixture(root.path().join("program"))),
        working_directory: command.working_directory.clone(),
        opencodex_home: home.clone(),
    };
    let pid_record = home.join("ocx.pid");
    fs::write(&pid_record, b"12345").unwrap();
    let target = data.join("manager-state/runtime-port-settings.json");
    let lock = crate::infrastructure::locking::lock_path_for(&target);
    for path in [&target, &lock] {
        assert!(
            !path.exists(),
            "fixture already contains {}",
            path.display()
        );
    }

    let status_at = Instant::now();
    let status = tauri::async_runtime::block_on(status_with_context(
        &context.runtime,
        &home,
        Some(&data),
        || false,
        status_at + Duration::from_secs(5),
    ));
    eprintln!(
        "bound PID-only Status: {status:?} elapsed={:?}",
        status_at.elapsed()
    );
    assert_eq!(status, Err(CollectError::Unreachable));
    assert!(status_at.elapsed() < Duration::from_secs(5));
    assert!(matches!(
        lookup(&context.runtime, &home),
        SlotLookup::NoMatchingSlot
    ));

    let now = Instant::now();
    let window =
        shared::ActionWindow::begin(command.action, now, now + Duration::from_secs(30)).unwrap();

    let result = crate::commands::windows_lifecycle024::execute(&command, &context, &data, window);
    eprintln!(
        "bound PID-only Start: {result:?} elapsed={:?}",
        now.elapsed()
    );
    assert!(
        matches!(&result, Err(AppError::RuntimeManaged { code, .. }) if code == "windows024_owner_unknown"),
        "{result:?}"
    );
    assert_eq!(fs::read(&pid_record).unwrap(), b"12345");
    assert_eq!(
        fs::read_dir(&home).unwrap().count(),
        1,
        "Start wrote a HOME record"
    );
    assert!(!target.exists(), "Start published port settings");
    assert!(!lock.exists(), "Start entered port preparation");
    let entry = slot(&context.runtime, &home, false).unwrap();
    assert!(
        entry.owner.try_lock().unwrap().is_none(),
        "Start retained an Owner"
    );
    fs::remove_file(&pid_record).unwrap();
    let gate_checked = std::cell::Cell::new(false);
    let retry_status = || {
        tauri::async_runtime::block_on(status_with_context(
            &context.runtime,
            &home,
            Some(&data),
            || {
                gate_checked.set(true);
                assert!(matches!(
                    entry.owner.try_lock(),
                    Err(std::sync::TryLockError::WouldBlock)
                ));
                true
            },
            Instant::now() + Duration::from_secs(5),
        ))
    };
    {
        let _starting = entry.owner.try_lock().unwrap();
        assert_eq!(retry_status(), Err(CollectError::Unreachable));
        assert!(!gate_checked.get(), "Status inspected a slot in use");
    }
    assert_eq!(retry_status(), Err(CollectError::Unreachable));
    assert!(
        gate_checked.get(),
        "refused Start left Status unable to recheck idle"
    );
    assert!(!target.exists());
    assert!(!lock.exists());
    eprintln!("Status rechecked the idle gate after Start refusal with an exclusive empty slot");
    root.close().expect("remove isolated PID-only fixture");
    eprintln!("bound PID-only fixture removed");
}

#[test]
fn team88_status_observation_rejects_a_writer_between_port_readbacks() {
    let root = tempfile::Builder::new()
        .prefix("ocxd024-team88-status-lock-")
        .tempdir_in(platform::home_dir().unwrap())
        .unwrap();
    let data = root.path();
    let target = data.join("manager-state/runtime-port-settings.json");
    let lock_path = locking::lock_path_for(&target);

    let first = open_idle_port_lock(data).expect("observe a fresh root");
    assert!(!lock_path.exists(), "Status created a lock file");
    assert!(first.recheck().is_ok());
    drop(TargetFileLock::lock(&target).expect("first writer can take the lock"));
    assert!(
        first.recheck().is_err(),
        "Status accepted a writer that took and released the lock during observation"
    );

    let next = open_idle_port_lock(data).expect("hold the existing lock for observation");
    assert!(matches!(
        TargetFileLock::try_lock_with_timeout(&target, Duration::ZERO),
        Err(AppError::TargetLockTimeout { .. })
    ));
    assert!(next.recheck().is_ok());
    drop(next);
    drop(TargetFileLock::lock(&target).expect("writer can acquire after Status releases"));
    assert!(!target.exists(), "observation wrote port settings");
    root.close().expect("remove isolated Status-lock fixture");
}

#[test]
fn start_port_lock_exhausts_action_window_without_publishing_settings() {
    let root = tempfile::tempdir().unwrap();
    let (command, context, data) = start_fixture(root.path());
    let path = data.join("manager-state/runtime-port-settings.json");
    let _lock = TargetFileLock::lock(&path).unwrap();
    let now = Instant::now();
    let window =
        shared::ActionWindow::begin(command.action, now, now + Duration::from_millis(750)).unwrap();

    let result = crate::commands::windows_lifecycle024::execute(&command, &context, &data, window);

    assert!(matches!(result, Err(AppError::Timeout)), "{result:?}");
    assert!(now.elapsed() < Duration::from_secs(2));
    assert!(!path.exists());
    assert!(fs::read_dir(&context.opencodex_home)
        .unwrap()
        .next()
        .is_none());
    let entry = slot(&context.runtime, &context.opencodex_home, false).unwrap();
    assert!(entry.owner.try_lock().unwrap().is_none());
}

const TEAM88_PORT_LOCK_HOST_TARGET: &str = "OCXD024_TEST_PORT_LOCK_HOST_TARGET";

#[test]
#[ignore = "spawned by team88_start_rejects_port_lock_held_by_another_host"]
fn team88_port_lock_host() {
    use std::io::Read;

    let path = PathBuf::from(std::env::var_os(TEAM88_PORT_LOCK_HOST_TARGET).unwrap());
    let _lock = TargetFileLock::lock(&path).expect("host acquire port settings lock");
    fs::write(path.with_extension("ready"), []).expect("signal lock acquired");
    let mut signal = [0];
    if std::io::stdin().read_exact(&mut signal).is_ok() {
        // Exit while the lock is live to exercise kernel release without Drop.
        std::process::exit(77);
    }
}

#[test]
fn team88_start_rejects_port_lock_held_by_another_host() {
    use std::{
        io::Write,
        process::{Child, Command, Stdio},
    };

    struct LockHost(Child);
    impl Drop for LockHost {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let fixture = tempfile::Builder::new()
        .prefix("ocxd024-team88-port-lock-host-")
        .tempdir_in(platform::home_dir().unwrap())
        .unwrap();
    let (mut command, context, data) = start_fixture(fixture.path());
    let target = data.join("manager-state/runtime-port-settings.json");
    let ready = target.with_extension("ready");
    let mut host = LockHost(
        Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "infrastructure::windows_official_lifecycle024::tests::team88_port_lock_host",
                "--ignored",
            ])
            .env(TEAM88_PORT_LOCK_HOST_TARGET, &target)
            .stdin(Stdio::piped())
            .spawn()
            .expect("spawn independent lock host"),
    );
    let host_pid = host.0.id();
    let ready_deadline = Instant::now() + Duration::from_secs(5);
    while !ready.exists() {
        assert_eq!(host.0.try_wait().unwrap(), None, "lock host exited early");
        assert!(
            Instant::now() < ready_deadline,
            "lock host never signalled readiness"
        );
        std::thread::sleep(Duration::from_millis(10));
    }

    for requested_port in [None, Some(49152)] {
        command.requested_port = requested_port;
        let start = Instant::now();
        let window =
            shared::ActionWindow::begin(command.action, start, start + Duration::from_secs(30))
                .unwrap();
        let result = match requested_port {
            None => {
                crate::commands::windows_lifecycle024::execute(&command, &context, &data, window)
            }
            Some(_) => execute(&context.runtime, &command, &data, window),
        };
        eprintln!(
            "lock host pid={host_pid} requested_port={requested_port:?} Start={result:?} elapsed_ms={}",
            start.elapsed().as_millis()
        );
        assert!(
            matches!(
                result,
                Err(AppError::TargetLockTimeout { timeout_ms: 3000 })
            ),
            "requested_port={requested_port:?}: {result:?}"
        );
        assert!(start.elapsed() < Duration::from_secs(30));
        assert_eq!(
            host.0.try_wait().unwrap(),
            None,
            "lock holder exited during Start"
        );
        assert!(!target.exists(), "Start published port settings");
        assert!(
            !data.join("logs").exists(),
            "Start reached launch preparation"
        );
        assert_eq!(fs::read_dir(&context.opencodex_home).unwrap().count(), 0);
        let entry = slot(&context.runtime, &context.opencodex_home, false).unwrap();
        assert!(
            entry.owner.try_lock().unwrap().is_none(),
            "Start retained an Owner"
        );
    }

    host.0.stdin.take().unwrap().write_all(&[1]).unwrap();
    let exit_deadline = Instant::now() + Duration::from_secs(5);
    let exit = loop {
        if let Some(exit) = host.0.try_wait().unwrap() {
            break exit;
        }
        assert!(Instant::now() < exit_deadline, "lock host did not exit");
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(exit.code(), Some(77));
    let lock = TargetFileLock::try_lock_with_timeout(&target, Duration::ZERO)
        .expect("reacquire port settings lock after host exits without Drop");
    assert_eq!(lock.read_metadata(0).unwrap(), b"");
    drop(lock);
    let fixture_path = fixture.path().to_owned();
    fixture
        .close()
        .expect("remove independent port lock fixture");
    assert!(!fixture_path.exists());
    eprintln!(
        "lock host exit=77; lock reacquired; fixture removed: {}",
        fixture_path.display()
    );
}

#[test]
#[ignore = "requires the pinned Windows runtime bundle in OCXD024_NATIVE_INPUT"]
fn team88_pinned_runtime_start_denials_have_no_launch_side_effects() {
    check_team88_start_denials(&[
        "missing-registration",
        "pending-registration",
        "pid-only",
        "port-lock",
    ]);
}

#[test]
fn team88_selected_image_scan_rejects_the_unqueryable_fixture() {
    let fixture = tempfile::Builder::new()
        .prefix("ocxd024-team88-image-scan-")
        .tempdir_in(platform::home_dir().unwrap())
        .unwrap();
    let root = fixture.path();
    let home = root.join("home");
    platform::create_private_dir_all(&home, 0o700).unwrap();
    let image = root.join(root.file_name().unwrap()).with_extension("exe");
    let system_root = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
    fs::copy(system_root.join("System32/whoami.exe"), &image).unwrap();
    let program = native::PinnedDirectory::open(root).unwrap();
    let scan = || {
        native::require_images_idle(&program, &[&image], Instant::now() + Duration::from_secs(5))
    };

    scan().expect("unique fixture image is idle before process creation");
    with_unqueryable_image(root, &image, &home, || {
        assert_eq!(
            scan().unwrap_err().raw_os_error(),
            Some(windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED as i32),
            "the selected image must remain unknown while its process cannot be queried"
        );
    });
    scan().expect("unique fixture image is idle after process cleanup");
    drop(program);
    fixture.close().expect("remove selected image fixture");
}

#[test]
#[ignore = "requires the pinned Windows runtime bundle in OCXD024_NATIVE_INPUT"]
fn team88_pinned_runtime_explicit_port_start_rejects_held_settings_lock() {
    check_team88_start_denials(&["explicit-port-lock"]);
}

fn with_unqueryable_image<T>(
    working_directory: &Path,
    executable: &Path,
    home: &Path,
    run: impl FnOnce() -> T,
) -> T {
    use std::{
        collections::BTreeMap,
        io,
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    };
    use windows_sys::Win32::{
        Foundation::ERROR_ACCESS_DENIED,
        Security::{
            InitializeAcl, InitializeSecurityDescriptor, SetKernelObjectSecurity,
            SetSecurityDescriptorDacl, ACL, ACL_REVISION, DACL_SECURITY_INFORMATION,
            SECURITY_DESCRIPTOR,
        },
        Storage::FileSystem::WRITE_DAC,
        System::{
            SystemServices::SECURITY_DESCRIPTOR_REVISION,
            Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    };

    let stdout = File::create(working_directory.join("fixture-stdout.log")).unwrap();
    let stderr = File::create(working_directory.join("fixture-stderr.log")).unwrap();
    let environment =
        BTreeMap::from([("SystemRoot".into(), std::env::var_os("SystemRoot").unwrap())]);
    let mut fixture = OwnedRuntime::create_suspended(
        LaunchSpec {
            executable,
            arguments: &[],
            working_directory,
            user_profile: working_directory,
            opencodex_home: home,
            environment: &environment,
            stdout: &stdout,
            stderr: &stderr,
        },
        Instant::now() + Duration::from_secs(30),
    )
    .unwrap();
    let pid = fixture.binding().process.pid;
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let raw = unsafe { OpenProcess(WRITE_DAC, 0, pid) };
        assert!(!raw.is_null(), "{}", io::Error::last_os_error());
        let process = unsafe { OwnedHandle::from_raw_handle(raw) };
        let mut acl = ACL::default();
        let mut descriptor = SECURITY_DESCRIPTOR::default();
        let descriptor = (&mut descriptor as *mut SECURITY_DESCRIPTOR).cast();
        assert_ne!(
            unsafe { InitializeAcl(&mut acl, std::mem::size_of::<ACL>() as u32, ACL_REVISION) },
            0
        );
        assert_ne!(
            unsafe { InitializeSecurityDescriptor(descriptor, SECURITY_DESCRIPTOR_REVISION) },
            0
        );
        assert_ne!(
            unsafe { SetSecurityDescriptorDacl(descriptor, 1, &acl, 0) },
            0
        );
        assert_ne!(
            unsafe {
                SetKernelObjectSecurity(
                    process.as_raw_handle(),
                    DACL_SECURITY_INFORMATION,
                    descriptor,
                )
            },
            0
        );
        let query = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if !query.is_null() {
            drop(unsafe { OwnedHandle::from_raw_handle(query) });
            panic!("fixture remained queryable");
        }
        let error = io::Error::last_os_error();
        assert_eq!(error.raw_os_error(), Some(ERROR_ACCESS_DENIED as i32));
        eprintln!(
            "fixture {} pid={pid} image query: {error:?}",
            executable.display()
        );
        run()
    }));
    let cleanup = fixture.force_owned_cleanup(Instant::now() + Duration::from_secs(3));
    eprintln!("suspended fixture pid={pid} cleanup={cleanup:?}");
    let cleanup = cleanup.expect("clean up the original fixture process");
    assert!(cleanup.final_state.complete_exit());
    match outcome {
        Ok(result) => result,
        Err(error) => std::panic::resume_unwind(error),
    }
}

fn check_team88_start_denials(cases: &[&str]) {
    use crate::modules::runtime::{bundled, RuntimeHandle};
    use std::{
        collections::HashSet,
        io,
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    };
    use windows_sys::Win32::{
        Foundation::{ERROR_NO_MORE_FILES, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
    };

    let child_pids = || {
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        assert_ne!(
            snapshot,
            INVALID_HANDLE_VALUE,
            "{}",
            io::Error::last_os_error()
        );
        let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..unsafe { std::mem::zeroed() }
        };
        assert_ne!(
            unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) },
            0
        );
        let mut children = HashSet::new();
        loop {
            if entry.th32ParentProcessID == std::process::id() {
                children.insert(entry.th32ProcessID);
            }
            if unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) } == 0 {
                assert_eq!(
                    io::Error::last_os_error().raw_os_error(),
                    Some(ERROR_NO_MORE_FILES as i32)
                );
                return children;
            }
        }
    };
    let listeners = |children: &HashSet<u32>| {
        native::tcp_listeners()
            .unwrap()
            .into_iter()
            .filter(|row| row.pid == std::process::id() || children.contains(&row.pid))
            .collect::<HashSet<_>>()
    };

    let profile = platform::home_dir().unwrap();
    let fixture = tempfile::Builder::new()
        .prefix("ocxd024-team88-start-denials-")
        .tempdir_in(&profile)
        .unwrap();
    let outcome = std::panic::catch_unwind(|| {
        let input = PathBuf::from(std::env::var_os("OCXD024_NATIVE_INPUT").unwrap());
        let manifest = fs::read(input.join("runtime-bundle.manifest.json")).unwrap();
        for &case in cases {
            let root = fixture.path().join(case);
            let data = root.join("desktop");
            let program = root.join("program");
            let home = root.join("opencodex/home");
            for dir in [&data, &program, home.parent().unwrap()] {
                platform::create_private_dir_all(dir, 0o700).unwrap();
            }
            data_root::initialize(&data).unwrap();
            let binding = data_root::load_runtime_config(&data).unwrap();
            assert!(data_root::runtime_binding_matches(&binding, &data, &home));
            bundled::versioned::provision(
                &program,
                &data,
                &input.join("runtime-bundle-0.2.24-win32-x64.tar.gz"),
                &manifest,
                "42539a22dde96977d7575077d3e27e4537fe2794a46c07c565a73cedb7a11a1a",
            )
            .expect("provision the pinned official Windows runtime");
            if case == "missing-registration" {
                platform::create_private_dir_all(&home, 0o700).unwrap();
            } else {
                provision_team88_status_home(&data, &home, &program).unwrap();
            }
            let runtime: SharedRuntimeExecutable =
                RuntimeHandle::initialize_versioned(&data, &program);
            assert_eq!(
                runtime.managed_program_identity().unwrap().package_version,
                "2.99.0"
            );
            let executable = runtime.executable().expect("pinned runtime entry exists");
            assert!(executable.is_file());
            let working_directory = if case == "explicit-port-lock" {
                root.clone()
            } else {
                profile.clone()
            };
            let mut command = ProcessCommand::new(
                LifecycleAction::Start,
                executable,
                working_directory.clone(),
                home.clone(),
            );
            if case == "explicit-port-lock" {
                command.requested_port = Some(49152);
            }
            let context = crate::state::ProcessContext {
                runtime,
                working_directory,
                opencodex_home: home.clone(),
            };
            let target = data.join("manager-state/runtime-port-settings.json");
            let lock_path = crate::infrastructure::locking::lock_path_for(&target);
            let pid_record = home.join("ocx.pid");
            let registration_path = home.join("windows024-registration.v1");
            if case == "pending-registration" {
                let deadline = Instant::now() + Duration::from_secs(5);
                let data_pin = native::PinnedDirectory::open_private(&data).unwrap();
                let home_pin = native::PinnedDirectory::open_private(&home).unwrap();
                let program_pin = native::PinnedDirectory::open(&program).unwrap();
                let mut registration =
                    Registration::open(&data_pin, &home_pin, &program_pin, deadline).unwrap();
                let pending = registration
                    .begin(RegistrationState::Fresh, deadline)
                    .unwrap();
                assert_eq!(pending.generation(), 1);
            }
            let held_lock = match case {
                "pid-only" => {
                    fs::write(&pid_record, b"12345").unwrap();
                    None
                }
                "port-lock" | "explicit-port-lock" => Some(TargetFileLock::lock(&target).unwrap()),
                "missing-registration" | "pending-registration" => None,
                _ => unreachable!("unexpected Start rejection fixture"),
            };
            assert!(!target.exists());
            assert_eq!(lock_path.exists(), held_lock.is_some());
            let home_entries = || {
                fs::read_dir(&home)
                    .unwrap()
                    .map(|entry| entry.unwrap().file_name())
                    .collect::<HashSet<_>>()
            };
            let launch_logs = || {
                let Ok(entries) = fs::read_dir(data.join("logs")) else {
                    assert!(!data.join("logs").exists(), "launch logs are unreadable");
                    return HashSet::new();
                };
                entries
                    .map(|entry| entry.unwrap().file_name())
                    .filter(|name| name.to_string_lossy().starts_with("windows024-"))
                    .collect::<HashSet<_>>()
            };
            let home_before = home_entries();
            let registration_before = fs::read(&registration_path);
            if case == "missing-registration" {
                assert_eq!(
                    registration_before.as_ref().unwrap_err().kind(),
                    io::ErrorKind::NotFound
                );
            } else {
                assert!(registration_before.is_ok());
            }
            let children_before = child_pids();
            let listeners_before = listeners(&children_before);
            assert!(launch_logs().is_empty());

            let run_start = || {
                let start_at = Instant::now();
                let window = shared::ActionWindow::begin(
                    command.action,
                    start_at,
                    start_at + Duration::from_secs(30),
                )
                .unwrap();
                let result = if case == "explicit-port-lock" {
                    execute(&context.runtime, &command, &data, window)
                } else {
                    crate::commands::windows_lifecycle024::execute(
                        &command, &context, &data, window,
                    )
                };
                (result, start_at.elapsed())
            };
            let (result, elapsed) = run_start();
            let children_after = child_pids();
            let new_children = children_after
                .difference(&children_before)
                .collect::<Vec<_>>();
            let listeners_after = listeners(&children_after);
            let new_listeners = listeners_after
                .difference(&listeners_before)
                .collect::<Vec<_>>();
            let logs_after = launch_logs();
            eprintln!("{case}: Start={result:?} elapsed_ms={} settings={} lock={} new_children={new_children:?} new_listeners={new_listeners:?} launch_logs={logs_after:?}", elapsed.as_millis(), target.exists(), lock_path.exists());
            if let Some(lock) = &held_lock {
                assert!(
                    matches!(
                        result,
                        Err(AppError::TargetLockTimeout { timeout_ms: 3000 })
                    ),
                    "{case}: {result:?}"
                );
                assert_eq!(lock.read_metadata(0).unwrap(), b"");
                assert!(
                    matches!(
                        TargetFileLock::try_lock_with_timeout(&target, Duration::ZERO),
                        Err(AppError::TargetLockTimeout { .. })
                    ),
                    "{case}: fixture lock was released"
                );
            } else {
                let expected_code = if case == "missing-registration" {
                    "windows024_registration_unknown"
                } else {
                    "windows024_owner_unknown"
                };
                assert!(
                    matches!(&result, Err(AppError::RuntimeManaged { code, .. }) if code == expected_code),
                    "{case}: {result:?}"
                );
                if case == "pending-registration" {
                    assert!(format!("{result:?}").contains("HOME 启动登记尚未闭合"));
                }
                if case == "pid-only" {
                    assert_eq!(fs::read(&pid_record).unwrap(), b"12345");
                }
            }
            assert!(
                elapsed < Duration::from_secs(30),
                "{case}: exceeded Start budget"
            );
            assert!(!target.exists(), "{case}: Start wrote port settings");
            assert_eq!(
                lock_path.exists(),
                held_lock.is_some(),
                "{case}: port lock changed"
            );
            assert_eq!(
                home_entries(),
                home_before,
                "{case}: Start wrote a HOME record"
            );
            match registration_before {
                Ok(bytes) => assert_eq!(fs::read(&registration_path).unwrap(), bytes),
                Err(_) => assert_eq!(
                    fs::read(&registration_path).unwrap_err().kind(),
                    io::ErrorKind::NotFound
                ),
            }
            assert!(
                logs_after.is_empty(),
                "{case}: Start reached the launch preparation boundary"
            );
            assert!(new_children.is_empty(), "{case}: Start left a new child");
            assert!(
                new_listeners.is_empty(),
                "{case}: Start left a new TCP listener"
            );
            let entry = slot(&context.runtime, &home, false).unwrap();
            assert!(
                entry.owner.try_lock().unwrap().is_none(),
                "{case}: Start retained an Owner"
            );
        }
    });
    if let Err(error) = outcome {
        eprintln!("retained failing fixture: {}", fixture.keep().display());
        std::panic::resume_unwind(error);
    }
    let path = fixture.path().to_owned();
    fixture
        .close()
        .expect("remove isolated Start denial fixture");
    eprintln!("fixture removed: {}", path.display());
}

struct TestFailureGuard {
    runtime: SharedRuntimeExecutable,
    home: PathBuf,
    evidence: PathBuf,
    sid: String,
}
impl Drop for TestFailureGuard {
    fn drop(&mut self) {
        let marker = self.evidence.join("wl1-final-owner.json");
        if marker.exists() {
            return;
        }
        let mut clean = false;
        let mut forced = false;
        if let Ok(entry) = slot(&self.runtime, &self.home, false) {
            if let Ok(mut locked) = entry.owner.try_lock() {
                if let Some(owner) = locked.as_mut() {
                    clean = owner.native.family_state().is_ok_and(|f| f.complete_exit());
                    if !clean {
                        forced = true;
                        clean = owner
                            .native
                            .force_owned_cleanup(Instant::now() + Duration::from_secs(5))
                            .is_ok_and(|f| f.final_state.complete_exit());
                    }
                }
            }
        }
        let _=fs::write(marker,serde_json::to_vec(&serde_json::json!({"sid":self.sid,"safeToRemoveTestIdentity":clean,"panicCleanup":true,"forced":forced,"ordinaryStopSuccess":false,"allAccepted":false})).unwrap());
    }
}
fn client_snapshot(profile: &Path) -> serde_json::Value {
    use std::os::windows::{fs::MetadataExt, io::AsRawHandle};
    use windows_sys::Win32::{
        Security::GetKernelObjectSecurity,
        Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION},
    };
    let mut rows = vec![];
    let mut queue = vec![profile.join(".codex"), profile.join(".grok")];
    while let Some(p) = queue.pop() {
        match fs::symlink_metadata(&p) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                rows.push(serde_json::json!({"path":p,"absent":true}));
                continue;
            }
            Err(e) => panic!("declared client snapshot unreadable: {e}"),
            Ok(m) => {
                assert_eq!(m.file_attributes() & 0x400, 0);
                if m.is_dir() {
                    for e in fs::read_dir(&p).unwrap() {
                        queue.push(e.unwrap().path())
                    }
                    continue;
                }
            }
        }
        assert!(rows.len() < 512);
        let f = OpenOptions::new()
            .access_mode(0x80020000)
            .share_mode(7)
            .open(&p)
            .unwrap();
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        assert_ne!(
            unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) },
            0
        );
        assert_eq!(info.nNumberOfLinks, 1);
        let mut needed = 0;
        unsafe {
            GetKernelObjectSecurity(f.as_raw_handle(), 7, std::ptr::null_mut(), 0, &mut needed)
        };
        assert!((1..=65536).contains(&needed));
        let mut sd = vec![0u8; needed as usize];
        assert_ne!(
            unsafe {
                GetKernelObjectSecurity(
                    f.as_raw_handle(),
                    7,
                    sd.as_mut_ptr().cast(),
                    needed,
                    &mut needed,
                )
            },
            0
        );
        rows.push(serde_json::json!({"path":p,"bytes":f.metadata().unwrap().len(),"sha256":hash::sha256_file(&p).unwrap(),"volume":info.dwVolumeSerialNumber,"fileId":((info.nFileIndexHigh as u64)<<32)|info.nFileIndexLow as u64,"securitySha256":hash::sha256_hex(&sd)}));
    }
    rows.sort_by_key(|v| v["path"].as_str().unwrap().to_owned());
    serde_json::json!(rows)
}
fn read_json(path: &Path, label: &str) -> serde_json::Value {
    match fs::read(path) {
        Ok(bytes) => match serde_json::from_slice::<serde_json::Value>(&bytes) {
            Ok(value) => serde_json::json!({"label":label,"path":path,"value":value}),
            Err(_) => serde_json::json!({"label":label,"path":path,"invalid":true}),
        },
        Err(error) => {
            serde_json::json!({"label":label,"path":path,"absent":error.kind()==std::io::ErrorKind::NotFound})
        }
    }
}

#[test]
fn expired_window_and_missing_owner_cannot_start_or_adopt() {
    let windows_spelling = "C:/exact/profile/runtime/bin".replace('/', &char::from(92).to_string());
    assert!(same(
        Path::new("C:/exact/profile/runtime/bin"),
        Path::new(&windows_spelling)
    ));
    assert!(!same(
        Path::new("C:/other/profile/runtime/bin"),
        Path::new(&windows_spelling)
    ));
    let now = Instant::now();
    assert!(shared::ActionWindow::begin(LifecycleAction::Start, now, now).is_err());
    let r = crate::infrastructure::runtime_executable::FixedRuntimeExecutable::unresolved();
    assert!(slot(&r, Path::new("C:/explicit-unowned-H"), false).is_err());
}

#[tokio::test]
async fn status_uses_original_deadline_without_inventing_an_owner() {
    let runtime = crate::infrastructure::runtime_executable::FixedRuntimeExecutable::unresolved();
    let home = Path::new("C:/explicit-unowned-H");
    let now = Instant::now();
    let deadline = now + crate::infrastructure::status_source::status_collect_timeout();

    assert_eq!(
        status(&runtime, home, now).await,
        Err(CollectError::Timeout)
    );
    assert_eq!(
        status(&runtime, home, deadline).await,
        Err(CollectError::Unreachable)
    );
}

#[test]
#[ignore = "requires a verified, provisioned Windows 2.99 candidate and a fresh diagnostic directory"]
fn provisioned_program_first_status_without_owner() {
    use crate::infrastructure::status_source::{status_collect_timeout, OfficialStatusSource};
    use crate::modules::{
        process::EnvironmentPolicy, runtime::RuntimeHandle, status::StatusSource,
    };

    let install = PathBuf::from(std::env::var_os("OCXD024_STATUS_PROBE_INSTALL").unwrap());
    let scratch = PathBuf::from(std::env::var_os("OCXD024_STATUS_PROBE_SCRATCH").unwrap());
    assert!(install.is_absolute() && install.is_dir());
    assert!(scratch.is_absolute());
    fs::create_dir(&scratch).expect("reserve a fresh diagnostic directory");
    let home = scratch.join("home");
    fs::create_dir(&home).unwrap();
    let runtime: SharedRuntimeExecutable =
        RuntimeHandle::initialize_versioned(&scratch.join("desktop"), &install);
    let source = OfficialStatusSource::new(
        runtime.clone(),
        &scratch,
        EnvironmentPolicy {
            opencodex_home: home.clone(),
            ..Default::default()
        },
    );
    let executor = tokio::runtime::Runtime::new().unwrap();
    let started = Instant::now();
    let identity = runtime.managed_program_identity();
    eprintln!(
        "identity elapsed_us={} result={:?}",
        started.elapsed().as_micros(),
        identity.as_ref().map(|i| &i.package_version)
    );
    assert_eq!(identity.unwrap().package_version, "2.99.0");
    assert!(runtime.executable().is_some_and(|entry| entry.is_file()));
    assert_eq!(status_collect_timeout(), Duration::from_secs(5));

    executor.block_on(async {
        let started = Instant::now();
        let result = status(&runtime, &home, started + status_collect_timeout()).await;
        eprintln!(
            "native no-owner elapsed_us={} result={result:?}",
            started.elapsed().as_micros()
        );
        assert_eq!(result, Err(CollectError::Unreachable));

        for (label, sample) in [
            ("full", OfficialStatusSource::fetch_at as fn(_, _) -> _),
            ("light", OfficialStatusSource::fetch_light_at),
        ] {
            let started = Instant::now();
            let result = sample(&source, started + status_collect_timeout());
            eprintln!(
                "{label} elapsed_us={} result={result:?}",
                started.elapsed().as_micros()
            );
            assert!(matches!(
                result,
                Err(CollectError::Unreachable | CollectError::Timeout)
            ));
        }
    });
    assert!(fs::read_dir(&home).unwrap().next().is_none());
    let owner_lookup = slot(&runtime, &home, false).err().expect("no owner slot");
    assert!(
        matches!(owner_lookup, AppError::RuntimeManaged { code, .. } if code == "windows024_owner_unknown")
    );
}
fn provision_team88_status_home(data: &Path, home: &Path, program: &Path) -> std::io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let data_pin = native::PinnedDirectory::open_private(data)?;
    let program_pin = native::PinnedDirectory::open_private(program)?;
    let home_pin = native::Registration::provision_home(&data_pin, home, &program_pin, deadline)?;
    assert_eq!(
        native::Registration::observe(&data_pin, &home_pin, &program_pin, deadline)?,
        native::RegistrationState::Fresh
    );
    Ok(())
}

#[test]
fn team88_data_root_initialization_leaves_final_home_to_native_registration() {
    let profile = platform::home_dir().unwrap();
    for existing in [false, true] {
        let root = tempfile::Builder::new()
            .prefix("ocxd024-team88-fresh-registration-")
            .tempdir_in(&profile)
            .unwrap();
        let data = root.path().join("desktop");
        let program = root.path().join("program");
        let home = root.path().join("opencodex/home");
        platform::create_private_dir_all(&program, 0o700).unwrap();
        platform::create_private_dir_all(home.parent().unwrap(), 0o700).unwrap();
        if existing {
            platform::create_private_dir_all(&home, 0o700).unwrap();
        }
        assert!(data_root::initialize(&data).unwrap());
        check_home_binding(&data, &home).unwrap();
        assert_eq!(home.try_exists().unwrap(), existing);

        let result = provision_team88_status_home(&data, &home, &program);
        if existing {
            assert_eq!(
                result.unwrap_err().kind(),
                std::io::ErrorKind::AlreadyExists
            );
            assert!(fs::read_dir(&home).unwrap().next().is_none());
        } else {
            result.unwrap();
            runtime_records_absent(&home).unwrap();
        }
        let path = root.path().to_owned();
        root.close().expect("remove native registration fixture");
        assert!(!path.try_exists().unwrap());
        eprintln!("native registration fixture removed: {}", path.display());
    }
}

fn fresh_team88_home() -> (tempfile::TempDir, SharedRuntimeExecutable, PathBuf, PathBuf) {
    use crate::modules::{
        data_root,
        runtime::{bundled, RuntimeHandle},
    };

    let profile = platform::home_dir().unwrap();
    let root = tempfile::Builder::new()
        .prefix("ocxd024-team88-idle-")
        .tempdir_in(&profile)
        .unwrap();
    let data = root.path().join("desktop");
    let program = root.path().join("program");
    let home = root.path().join("opencodex/home");
    for dir in [&program, home.parent().unwrap()] {
        platform::create_private_dir_all(dir, 0o700).unwrap();
    }
    data_root::initialize(&data).unwrap();
    check_home_binding(&data, &home).unwrap();
    assert!(!home.try_exists().unwrap());

    let input = PathBuf::from(std::env::var_os("OCXD024_NATIVE_INPUT").unwrap());
    let manifest = fs::read(input.join("runtime-bundle.manifest.json")).unwrap();
    bundled::versioned::provision(
        &program,
        &data,
        &input.join("runtime-bundle-0.2.24-win32-x64.tar.gz"),
        &manifest,
        "42539a22dde96977d7575077d3e27e4537fe2794a46c07c565a73cedb7a11a1a",
    )
    .expect("provision the pinned official Windows runtime");
    let runtime: SharedRuntimeExecutable = RuntimeHandle::initialize_versioned(&data, &program);
    assert_eq!(
        runtime.managed_program_identity().unwrap().package_version,
        "2.99.0"
    );
    provision_team88_status_home(&data, &home, &program).expect("provision the fresh test HOME");
    runtime_records_absent(&home).unwrap();
    (root, runtime, home, data)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires the pinned Windows runtime bundle in OCXD024_NATIVE_INPUT"]
async fn team88_binding_lease_checks_fresh_and_pending_without_enabling_start() {
    use crate::infrastructure::status_source::{status_collect_timeout, OfficialStatusSource};
    use crate::modules::{process::EnvironmentPolicy, status::StatusCollector};
    use crate::state::SharedRuntimeInstall;
    use crate::types::status::RuntimeState;
    let (root, runtime, home, data) = fresh_team88_home();
    let gate = SharedRuntimeInstall::new();
    let source = OfficialStatusSource::new(
        runtime,
        &home,
        EnvironmentPolicy {
            opencodex_home: home.clone(),
            ..Default::default()
        },
    )
    .with_data_root(data.clone())
    .with_mutation_gate(gate.clone());
    let mut collector = StatusCollector::new(source);
    let lease = gate.acquire().unwrap();
    let foreign = SharedRuntimeInstall::new().acquire().unwrap();
    assert_eq!(collector.refresh(), Err(CollectError::Unreachable));
    assert_eq!(
        collector.runtime_for_binding(&foreign),
        Err(CollectError::Unreachable)
    );
    assert_eq!(
        collector.runtime_for_binding(&lease),
        Ok(RuntimeState::Stopped)
    );
    assert!(!collector.snapshot().can_start);
    {
        let deadline = Instant::now() + status_collect_timeout();
        let data_pin = native::PinnedDirectory::open_private(&data).unwrap();
        let home_pin = native::PinnedDirectory::open_private(&home).unwrap();
        let program_pin = native::PinnedDirectory::open(&root.path().join("program")).unwrap();
        Registration::open(&data_pin, &home_pin, &program_pin, deadline)
            .unwrap()
            .begin(RegistrationState::Fresh, deadline)
            .unwrap();
    }
    assert_eq!(
        collector.runtime_for_binding(&lease),
        Err(CollectError::Unreachable)
    );
    assert!(!collector.snapshot().can_start);
    let fixture = root.path().to_owned();
    root.close().expect("remove isolated binding fixture");
    assert!(!fixture.try_exists().unwrap());
}

#[test]
#[ignore = "requires the pinned Windows runtime bundle in OCXD024_NATIVE_INPUT"]
fn team88_bound_empty_home_evidence_within_five_seconds() {
    use crate::infrastructure::status_source::status_collect_timeout;

    let (root, runtime, home, data) = fresh_team88_home();
    let target = data.join("manager-state/runtime-port-settings.json");
    assert!(!target.try_exists().unwrap());
    let started = Instant::now();
    let deadline = started + status_collect_timeout();
    let result = (|| {
        let lock = open_idle_port_lock(&data)?;
        runtime_records_absent(&home)?;
        let evidence = collect_home_idle_evidence(
            &runtime,
            &home,
            &data,
            deadline,
            || read_port_without_listener(&data, &home),
            None,
        )?;
        evidence.recheck(&data, &home, deadline)?;
        let current = read_port_without_listener(&data, &home)?;
        lock.recheck()?;
        budget(deadline)?;
        Ok::<_, AppError>((
            evidence.registration,
            evidence.settings_revision == current.revision,
        ))
    })();
    let elapsed = started.elapsed();
    let settings_absent = !target.try_exists().unwrap();
    eprintln!(
        "bound empty HOME evidence: elapsed_ms={} result={result:?} settings_absent={settings_absent}",
        elapsed.as_millis()
    );
    if !matches!(result, Ok((RegistrationState::Fresh, true)))
        || elapsed >= status_collect_timeout()
        || !settings_absent
    {
        let fixture = root.keep();
        panic!(
            "bound empty HOME evidence did not hold: {result:?}, {elapsed:?}, settings_absent={settings_absent}; retained fixture at {}",
            fixture.display()
        );
    }
    let fixture = root.path().to_owned();
    root.close().expect("remove isolated HOME evidence fixture");
    assert!(!fixture.try_exists().unwrap());
    eprintln!("fixture removed: {}", fixture.display());
}

#[test]
#[ignore = "requires the pinned Windows runtime bundle in OCXD024_NATIVE_INPUT"]
fn team88_bound_empty_home_status_can_start_within_five_seconds() {
    use crate::infrastructure::status_source::status_collect_timeout;
    use crate::modules::status::{StatusCollector, StatusSource};

    struct NativeIdleSource<'a> {
        runtime: &'a SharedRuntimeExecutable,
        home: &'a Path,
        data: &'a Path,
    }

    impl StatusSource for NativeIdleSource<'_> {
        fn fetch(&self) -> Result<serde_json::Value, CollectError> {
            self.fetch_at(Instant::now() + status_collect_timeout())
        }

        fn fetch_at(&self, deadline: Instant) -> Result<serde_json::Value, CollectError> {
            tauri::async_runtime::block_on(status_with_context(
                self.runtime,
                self.home,
                Some(self.data),
                || false,
                deadline,
            ))
        }
    }

    let (root, runtime, home, data) = fresh_team88_home();
    let mut collector = StatusCollector::new(NativeIdleSource {
        runtime: &runtime,
        home: &home,
        data: &data,
    });
    let outside = root.path().join("unrelated");
    let outside_home = outside.join("home");
    platform::create_private_dir_all(&outside_home, 0o700).unwrap();
    let image = outside.join("node.exe");
    fs::copy(std::env::current_exe().unwrap(), &image).unwrap();
    let (result, elapsed) = with_unqueryable_image(&outside, &image, &outside_home, || {
        let started = Instant::now();
        let result = collector.refresh();
        (result, started.elapsed())
    });
    let can_start = collector.snapshot().can_start;
    eprintln!("bound empty HOME with unrelated inaccessible Node: elapsed_ms={} can_start={can_start} refresh={result:?}", elapsed.as_millis());
    if elapsed >= status_collect_timeout() || !can_start {
        panic!("first Status failed: {elapsed:?} can_start={can_start} refresh={result:?}; fixture retained: {}", root.keep().display());
    }
    // Simulate a new host finding a generation whose creator exited before readiness.
    {
        let deadline = Instant::now() + status_collect_timeout();
        let data_pin = native::PinnedDirectory::open_private(&data).unwrap();
        let home_pin = native::PinnedDirectory::open_private(&home).unwrap();
        let program_pin = native::PinnedDirectory::open(&root.path().join("program")).unwrap();
        Registration::open(&data_pin, &home_pin, &program_pin, deadline)
            .unwrap()
            .begin(RegistrationState::Fresh, deadline)
            .unwrap();
    }
    let mut successor = StatusCollector::new(NativeIdleSource {
        runtime: &runtime,
        home: &home,
        data: &data,
    });
    let started = Instant::now();
    let result = successor.refresh();
    let elapsed = started.elapsed();
    let snapshot = successor.snapshot();
    eprintln!(
        "pending HOME: elapsed_ms={} can_start={} runtime={:?} refresh={result:?}",
        elapsed.as_millis(),
        snapshot.can_start,
        snapshot.matrix.runtime
    );
    if elapsed >= status_collect_timeout()
        || snapshot.can_start
        || snapshot.matrix.runtime != crate::types::status::RuntimeState::Unreachable
        || !matches!(result, Err(CollectError::Unreachable))
    {
        panic!(
            "pending Status failed; fixture retained: {}",
            root.keep().display()
        );
    }
    let fixture = root.path().to_owned();
    root.close().expect("remove isolated empty HOME fixture");
    assert!(!fixture.try_exists().unwrap());
    eprintln!("fixture removed: {}", fixture.display());
}

#[test]
fn team88_bound_home_rejects_locked_port_and_unowned_ipv4_and_ipv6_listeners() {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpListener};

    let profile = platform::home_dir().unwrap();
    let fixture = tempfile::Builder::new()
        .prefix("ocxd024-team88-denial-")
        .tempdir_in(profile)
        .unwrap();
    let data = fixture.path().join("desktop");
    let home = fixture.path().join("opencodex/home");
    for dir in [&data, &home] {
        platform::create_private_dir_all(dir, 0o700).unwrap();
    }
    data_root::initialize(&data).unwrap();
    let binding = data_root::load_runtime_config(&data).unwrap();
    assert!(data_root::runtime_binding_matches(&binding, &data, &home));
    let runtime: SharedRuntimeExecutable = Arc::new(ManagedFixture(fixture.path().join("program")));
    let target = data.join("manager-state/runtime-port-settings.json");
    let verify_refusal = |deadline, expected| {
        assert_eq!(
            tauri::async_runtime::block_on(status_with_context(
                &runtime,
                &home,
                Some(&data),
                || false,
                deadline,
            )),
            Err(expected)
        );
        assert!(fs::read_dir(&home).unwrap().next().is_none());
        assert!(matches!(
            lookup(&runtime, &home),
            SlotLookup::NoMatchingSlot
        ));
    };
    let deadline = || Instant::now() + Duration::from_secs(5);

    assert_eq!(read_idle_port(&data, &home).unwrap().port, None);
    assert!(!crate::infrastructure::locking::lock_path_for(&target).exists());
    {
        let _lock = TargetFileLock::lock(&target).unwrap();
        assert!(
            read_idle_port(&data, &home).is_err(),
            "held port lock was accepted"
        );
        verify_refusal(deadline(), CollectError::Unreachable);
        assert!(!target.exists(), "a refusal published port settings");
    }
    assert_eq!(read_idle_port(&data, &home).unwrap().port, None);
    verify_refusal(Instant::now(), CollectError::Timeout);
    assert!(!target.exists());

    for ip in [
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(Ipv6Addr::LOCALHOST),
    ] {
        let listener = TcpListener::bind((ip, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let settings = serde_json::to_vec(&serde_json::json!({
            "schemaVersion": 1, "mode": "fixed", "home": home, "port": port
        }))
        .unwrap();
        crate::infrastructure::atomic_write::atomic_write(&target, &settings, 0o600).unwrap();
        let rows = || {
            native::tcp_listeners()
                .unwrap()
                .into_iter()
                .filter(|row| row.port == port)
                .collect::<Vec<_>>()
        };
        let before = rows();
        assert_eq!(
            before.len(),
            1,
            "unexpected initial listeners for {ip}:{port}"
        );
        assert_eq!(before[0].address, ip);
        assert_eq!(before[0].pid, std::process::id());
        let result = read_idle_port(&data, &home);
        assert!(
            matches!(&result, Err(AppError::RuntimeManaged { code, .. }) if code == "windows024_unowned_listener"),
            "wrong refusal for {ip}:{port}: {result:?}"
        );
        verify_refusal(deadline(), CollectError::Unreachable);
        assert_eq!(fs::read(&target).unwrap(), settings);
        assert_eq!(rows(), before, "refusal changed the listening endpoints");
    }
    fixture.close().expect("remove refusal fixture");
}

#[test]
fn team88_start_refuses_unowned_listeners_before_port_preparation() {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpListener};

    let root = tempfile::Builder::new()
        .prefix("ocxd024-team88-listener-start-")
        .tempdir_in(platform::home_dir().unwrap())
        .unwrap();
    let target = root
        .path()
        .join("data/manager-state/runtime-port-settings.json");
    let lock = crate::infrastructure::locking::lock_path_for(&target);
    let (command, context, data) = start_fixture(root.path());

    for ip in [
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(Ipv6Addr::LOCALHOST),
    ] {
        let listener = TcpListener::bind((ip, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let settings = serde_json::to_vec(&serde_json::json!({
            "schemaVersion": 1, "mode": "auto", "home": context.opencodex_home, "port": port
        }))
        .unwrap();
        crate::infrastructure::atomic_write::atomic_write(&target, &settings, 0o600).unwrap();
        let rows = || {
            native::tcp_listeners()
                .unwrap()
                .into_iter()
                .filter(|row| row.port == port)
                .collect::<Vec<_>>()
        };
        let before = rows();
        assert_eq!(before.len(), 1, "unexpected listeners for {ip}:{port}");
        assert_eq!(before[0].address, ip);
        assert_eq!(before[0].pid, std::process::id());
        let start_at = Instant::now();
        let window = shared::ActionWindow::begin(
            LifecycleAction::Start,
            start_at,
            start_at + Duration::from_secs(30),
        )
        .unwrap();
        let result =
            crate::commands::windows_lifecycle024::execute(&command, &context, &data, window);
        eprintln!(
            "{ip}:{port} Start={result:?} elapsed_ms={} settings_unchanged={} lock_created={}",
            start_at.elapsed().as_millis(),
            fs::read(&target).unwrap() == settings,
            lock.exists(),
        );
        assert_eq!(
            fs::read(&target).unwrap(),
            settings,
            "{ip}: Start rewrote port settings"
        );
        assert!(
            matches!(&result, Err(AppError::RuntimeManaged { code, .. }) if code == "windows024_unowned_listener"),
            "{ip}: {result:?}"
        );
        assert!(!lock.exists(), "Start reached port preparation");
        assert!(
            !data.join("logs").exists(),
            "Start reached launch preparation"
        );
        assert_eq!(rows(), before, "Start changed the listening endpoints");
        assert!(fs::read_dir(&context.opencodex_home)
            .unwrap()
            .next()
            .is_none());
    }
    root.close().expect("remove Start listener fixture");
    eprintln!("Start listener fixture removed");
}

#[test]
fn team88_expired_start_refuses_before_port_preparation() {
    let root = tempfile::Builder::new()
        .prefix("ocxd024-team88-expired-start-")
        .tempdir_in(platform::home_dir().unwrap())
        .unwrap();
    let (command, context, data) = start_fixture(root.path());
    let started = Instant::now();
    let deadline = started + Duration::from_millis(250);
    let window = shared::ActionWindow::begin(LifecycleAction::Start, started, deadline).unwrap();
    std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
    assert!(matches!(window.remaining(), Err(AppError::Timeout)));

    let result = crate::commands::windows_lifecycle024::execute(&command, &context, &data, window);
    eprintln!(
        "expired Start={result:?} elapsed_ms={}",
        started.elapsed().as_millis()
    );
    assert!(matches!(result, Err(AppError::Timeout)), "{result:?}");
    assert!(
        !data.join("manager-state").exists(),
        "Start prepared a port"
    );
    assert!(!data.join("logs").exists(), "Start prepared launch logs");
    assert!(fs::read_dir(&context.opencodex_home)
        .unwrap()
        .next()
        .is_none());
    assert!(matches!(
        lookup(&context.runtime, &context.opencodex_home),
        SlotLookup::NoMatchingSlot
    ));
    root.close().expect("remove expired Start fixture");
    eprintln!("expired Start fixture removed");
}

#[test]
fn restart_inherits_original_stop_subwindow_and_production_runner_opts_in() {
    let now = Instant::now();
    let w =
        shared::ActionWindow::begin(LifecycleAction::Restart, now, now + Duration::from_secs(45))
            .unwrap();
    assert_eq!(w.deadline(), now + Duration::from_secs(30));
    assert_eq!(w.stop_deadline(), now + Duration::from_secs(10));
    assert!(
        crate::infrastructure::process_runner::ControlledProcessRunner::new("C:/profile")
            .uses_windows_official024_owner()
    );
}

#[test]
#[ignore = "one ordinary Windows account; fresh production layout under %USERPROFILE%; fixed official2.99"]
fn r2_boundary_single_user() {
    use crate::modules::extensions::{
        client_targets,
        discovery::RawServerDefinition,
        projection::{self, ProjectionCommand},
        ClientId,
    };
    use crate::modules::runtime::{bundled, RuntimeHandle};
    use crate::modules::status::StatusSource;
    use serde_json::json;
    use std::io::Write;

    let token = native::current_identity().unwrap();
    assert!(!token.elevated, "ordinary token required");
    let profile = platform::home_dir().unwrap();
    let evidence = PathBuf::from(std::env::var_os("OCXD024_NATIVE_EVIDENCE").unwrap());
    let input = PathBuf::from(std::env::var_os("OCXD024_NATIVE_INPUT").unwrap());
    fs::create_dir_all(&evidence).unwrap();
    let event = |name: &str, value: serde_json::Value| {
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(evidence.join("r2-events.jsonl"))
            .unwrap();
        writeln!(f, "{}", json!({"event":name,"facts":value})).unwrap();
        f.sync_all().unwrap();
    };
    event(
        "start",
        json!({"sid":token.sid,"session":token.session_id,"elevated":false,"profile":profile,
            "layout":"production .codex-desktop under the current profile"}),
    );

    let aggregate = profile.join(".codex-desktop");
    // Reserve a new root using an exclusive create. Existing directories,
    // reparse points, and inaccessible paths must never become cleanup targets.
    let reserved = fs::create_dir(&aggregate);
    event(
        "layout-preflight",
        json!({"aggregate":aggregate,"created":reserved.is_ok(),
            "error":reserved.as_ref().err().map(ToString::to_string)}),
    );
    reserved.expect("a fresh .codex-desktop root in a disposable profile is required");
    let data = aggregate.join("desktop");
    let program = aggregate.join("program");
    let home = aggregate.join("opencodex/home");
    let daily_config = profile.join(".codex/config.toml");
    let daily_before = fs::metadata(&daily_config)
        .ok()
        .map(|m| {
            json!({"exists":true,"mtime":m.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs(),
                "sha256":hash::sha256_file(&daily_config).unwrap()})
        })
        .unwrap_or_else(|| json!({"exists":false}));
    let daily_dir_before = fs::metadata(profile.join(".codex")).ok().is_some();
    event(
        "daily-before",
        json!({"config":daily_before,"dir":daily_dir_before}),
    );

    for p in [&data, &program] {
        platform::create_private_dir_all(p, 0o700).unwrap();
    }
    crate::modules::data_root::initialize(&data).unwrap();
    let descriptor = fs::read(input.join("runtime-bundle.manifest.json")).unwrap();
    assert_eq!(
        hash::sha256_hex(&descriptor),
        "42539a22dde96977d7575077d3e27e4537fe2794a46c07c565a73cedb7a11a1a"
    );
    let bundle = input.join("runtime-bundle-0.2.24-win32-x64.tar.gz");
    assert_eq!(fs::metadata(&bundle).unwrap().len(), 274033721);
    assert_eq!(
        hash::sha256_file(&bundle).unwrap(),
        "14ef6025a9554e9b37ae2bce0c32d6206a4f82ccacb3d07ade20d5e3adaacba7"
    );
    let provision = bundled::versioned::provision(
        &program,
        &data,
        &bundle,
        &descriptor,
        "42539a22dde96977d7575077d3e27e4537fe2794a46c07c565a73cedb7a11a1a",
    );
    event(
        "provision",
        json!({"ok":provision.is_ok(),"result":provision.as_ref().map(|r|format!("{r:?}")),"error":provision.as_ref().err().map(ToString::to_string)}),
    );
    provision.unwrap();
    let runtime: SharedRuntimeExecutable = RuntimeHandle::initialize_versioned(&data, &program);
    let managed = runtime.managed_installation_root().unwrap();
    let managed_codex = crate::modules::extensions::managed_codex_root(&data).unwrap();
    assert_eq!(managed_codex, crate::modules::process::client_home(&home));
    event(
        "managed-roots",
        json!({"dataRoot":data,"programRoot":program,"opencodexHome":home,"codexRoot":managed_codex,"executable":runtime.executable(),"identity":runtime.managed_program_identity().map(|i|i.package_version).ok()}),
    );

    // One MCP definition, Codex only. Disabling the other five targets first
    // keeps the write scope to the Desktop-managed Codex root.
    let targets = client_targets(&data, &profile);
    let codex = targets
        .iter()
        .find(|t| t.client_id == ClientId::Codex)
        .unwrap()
        .clone();
    assert_eq!(codex.mcp_config_path, home.join("codex-client/config.toml"));
    let mut config = crate::modules::extensions::ExtensionConfig::default();
    config.set_enabled(ClientId::Codex, true);
    for client in targets
        .iter()
        .map(|t| t.client_id)
        .filter(|c| *c != ClientId::Codex)
    {
        config.set_enabled(client, false);
    }
    let saved = crate::modules::extensions::ProjectionFingerprint::create(
        config.fingerprint(),
        chrono::Utc::now(),
    );
    crate::infrastructure::atomic_write::atomic_write(
        &projection::config_path(&data),
        &serde_json::to_vec_pretty(&serde_json::json!({"config":config,"fingerprint":saved}))
            .unwrap(),
        0o600,
    )
    .unwrap();
    let add = projection::execute(
        &data,
        &targets,
        ProjectionCommand::AddMcp {
            definition: RawServerDefinition {
                name: format!("proof_probe_{}", uuid::Uuid::new_v4()),
                value: json!({"command":r"C:\Windows\System32\cmd.exe","args":["/c","exit","0"]}),
            },
        },
    );
    event(
        "mcp-add",
        json!({"ok":add.is_ok(),"written":add.as_ref().ok().map(|r|r.mcp_written.clone()),"error":add.as_ref().err().map(|e|format!("{e:?}")),
            "codexConfig":codex.mcp_config_path,"codexRoot":managed_codex}),
    );
    let add = add.unwrap();
    assert_eq!(add.mcp_written, vec!["codex".to_string()]);
    let text = fs::read_to_string(&codex.mcp_config_path).unwrap();
    assert!(text.contains("proof_probe"), "Codex MCP write missing");
    let daily_after = fs::metadata(&daily_config)
        .ok()
        .map(|m| {
            json!({"exists":true,"mtime":m.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs(),
                "sha256":hash::sha256_file(&daily_config).unwrap()})
        })
        .unwrap_or_else(|| json!({"exists":false}));
    event(
        "daily-after",
        json!({"config":daily_after,"unchanged":daily_after==daily_before,"dirStillPresent":fs::metadata(profile.join(".codex")).ok().is_some()}),
    );
    assert_eq!(daily_after, daily_before, "real ~/.codex changed");

    let context = crate::state::ProcessContext {
        runtime: runtime.clone(),
        working_directory: profile.clone(),
        opencodex_home: home.clone(),
    };
    let runner =
        Mutex::new(crate::infrastructure::process_runner::ControlledProcessRunner::new(&profile));
    let log = crate::infrastructure::runtime_log::RuntimeLog::new(&data);
    let run = |action| {
        let at = Instant::now();
        let result = crate::commands::process_action_with_runner(
            crate::types::process_action::ProcessActionRequest {
                action,
                confirm: true,
            },
            &runner,
            &context,
            &log,
            None,
        );
        event(
            "action",
            json!({"action":action,"elapsedMs":at.elapsed().as_millis(),"ok":result.as_ref().ok(),
            "error":result.as_ref().err().map(ToString::to_string),
            "resultError":result.as_ref().ok().and_then(|v|v.failure.as_ref()).map(|f|f.code.clone()),
            "stage":slot(&runtime,&home,false).ok().and_then(|s|s.owner.try_lock().ok().and_then(|mut o|o.as_mut().map(|o|o.stage)))}),
        );
        result
    };
    let program_now = profile.join(".codex-desktop/program");
    let installed_before = read_json(
        &program_now.join("runtime/current.json"),
        "current.json before Start",
    );
    let started = run(LifecycleAction::Start);
    let installed_after = read_json(
        &program_now.join("runtime/current.json"),
        "current.json after Start",
    );
    let environment = crate::modules::process::EnvironmentPolicy {
        home: Some(profile.clone().into_os_string()),
        opencodex_home: home.clone(),
        ..Default::default()
    };
    let source = crate::infrastructure::status_source::OfficialStatusSource::new(
        runtime.clone(),
        &profile,
        environment,
    )
    .with_data_root(data.clone());
    let statuses = std::thread::scope(|s| {
        s.spawn(|| {
            tauri::async_runtime::block_on(async {
                let mut out = vec![];
                for _ in 0..3 {
                    let at = Instant::now();
                    let result = source.fetch();
                    out.push(
                        json!({"elapsedMs":at.elapsed().as_millis(),"ok":result.as_ref().is_ok(),
                        "status":result.as_ref().ok().and_then(|v|v.get("status").cloned())}),
                    );
                }
                out
            })
        })
        .join()
        .unwrap()
    });
    event("status", json!(statuses));
    let stopped = run(LifecycleAction::Stop);
    if stopped
        .as_ref()
        .is_ok_and(|r| r.result != Some(LifecycleResult::Stopped))
    {
        if let Ok(entry) = slot(&runtime, &home, false) {
            if let Ok(mut owner) = entry.owner.try_lock() {
                if let Some(owner) = owner.as_mut() {
                    let records: Vec<_> = ["runtime-port.json", "ocx.pid"]
                        .into_iter()
                        .map(|name| match fs::symlink_metadata(home.join(name)) {
                            Ok(_) => json!({"name":name,"present":true}),
                            Err(e) => json!({"name":name,"absent":e.kind()==std::io::ErrorKind::NotFound,"kind":format!("{:?}",e.kind())}),
                        })
                        .collect();
                    let listeners = owner
                        .original_listeners
                        .as_ref()
                        .zip(owner.service.as_ref())
                        .map(|(snapshot, (_, port, _))| {
                            native::listener_exit_readback(snapshot, *port)
                                .map(|r| r.len())
                                .map_err(|e| e.to_string())
                        });
                    event(
                        "stop-failure-native",
                        json!({"stage":owner.stage,"service":owner.service,"records":records,"listeners":listeners}),
                    );
                }
            }
        }
    }
    event(
        "summary",
        json!({"started":started.as_ref().is_ok_and(|r|r.result==Some(LifecycleResult::Started)),
            "statusOk":statuses.iter().all(|s|s["status"]=="running"),
            "stopped":stopped.as_ref().is_ok_and(|r|r.result==Some(LifecycleResult::Stopped)),
            "managedRoot":managed,"codexRoot":managed_codex,
            "sid":token.sid,"session":token.session_id}),
    );
    drop(source);
    drop(runner);
    drop(context);
    let force = slot(&runtime, &home, false).ok().and_then(|s| {
        let mut owner = s.owner.try_lock().ok()?;
        let owner = owner.as_mut()?;
        let state = owner.native.family_state().ok();
        let forced = if state.as_ref().is_some_and(|s| !s.complete_exit()) {
            owner.native.force_owned_cleanup(Instant::now() + Duration::from_secs(5)).ok()
        } else {
            None
        };
        Some(json!({"stage":owner.stage,"state":state.map(|s|json!({"total":s.total_processes,"active":s.active_processes,"retained":s.retained_members.len()})),
            "forced":forced.map(|f|f.final_state.complete_exit())}))
    });
    event(
        "explicit-failure-cleanup",
        force.clone().unwrap_or(serde_json::Value::Null),
    );
    let stopped_ok = stopped
        .as_ref()
        .is_ok_and(|r| r.result == Some(LifecycleResult::Stopped));
    let start_ok = started
        .as_ref()
        .is_ok_and(|r| r.result == Some(LifecycleResult::Started));
    let release = if stopped_ok {
        release_stopped_owner_for_test(&runtime, &home)
    } else {
        Err(crate::errors::AppError::NotConfigured)
    };
    drop(runtime);
    let cleanup = if release.is_ok() {
        fs::remove_dir_all(&aggregate)
    } else {
        Err(std::io::Error::other(
            "failed Stop retains the production layout",
        ))
    };
    let residue = fs::metadata(&aggregate).ok().is_some();
    let leftover = std::process::Command::new("powershell.exe")
        .args(["-NoProfile","-Command","Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -like '*\\.codex-desktop\\*' } | Select-Object ProcessId,ExecutablePath,SessionId | ConvertTo-Json -Compress"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string());
    event(
        "cleanup",
        json!({"removeOk":cleanup.is_ok(),"aggregatePresent":residue,"leftover":leftover,
            "dailyConfig":daily_after,"accountCreated":false,"stopped":stopped_ok,
            "programBefore":installed_before,"programAfter":installed_after}),
    );
    assert!(cleanup.is_ok(), "one-off production layout cleanup failed");
    assert!(!residue, "one-off production layout residue");
    assert!(start_ok, "production Start did not reach the running state");
    assert!(statuses.iter().all(|s| s["status"] == "running"));
    assert!(
        stopped_ok,
        "production Stop did not reach the stopped state"
    );
}

#[test]
#[ignore = "two already-provisioned ordinary Windows profiles; read-only startup roots"]
fn r2_boundary_two_accounts() {
    use serde_json::json;

    let token = native::current_identity().unwrap();
    assert!(!token.elevated, "ordinary token required");
    let evidence = PathBuf::from(std::env::var_os("OCXD024_NATIVE_EVIDENCE").unwrap());
    fs::create_dir_all(&evidence).unwrap();
    let current = platform::home_dir().unwrap();
    let users = [
        (token.sid.clone(), current.clone()),
        (
            std::env::var("OCXD024_SECOND_SID").unwrap(),
            PathBuf::from(std::env::var_os("OCXD024_SECOND_PROFILE").unwrap()),
        ),
    ];
    let roots: Vec<_> = users
        .iter()
        .map(|(sid, profile)| {
            let aggregate = profile.join(".codex-desktop");
            let data = aggregate.join("desktop");
            let home = aggregate.join("opencodex/home");
            let codex = crate::modules::process::client_home(&home);
            let marker = aggregate.join("manager-state/data-root.json");
            json!({
                "sid":sid,
                "profile":profile,
                "aggregate":aggregate,
                "dataRoot":data,
                "opencodexHome":home,
                "codexRoot":codex,
                "aggregateExists":aggregate.is_dir(),
                "metadataExists":marker.is_file(),
                "metadataSha256":fs::read(&marker).ok().map(|b|hash::sha256_hex(&b))
            })
        })
        .collect();
    let distinct = roots[0]["aggregate"] != roots[1]["aggregate"]
        && roots[0]["dataRoot"] != roots[1]["dataRoot"]
        && roots[0]["codexRoot"] != roots[1]["codexRoot"];
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(evidence.join("r2-two-accounts.jsonl"))
        .unwrap();
    std::io::Write::write_all(
        &mut file,
        format!(
            "{}\n",
            json!({"currentSid":token.sid,"accountCount":users.len(),"roots":roots,"distinct":distinct})
        )
        .as_bytes(),
    )
    .unwrap();
    file.sync_all().unwrap();
    assert!(distinct, "each account must have its own managed root");
}

#[test]
#[ignore = "one fresh ordinary ocxw1d Profile; fixed official2.99, no MSI/CLI or upstream request"]
fn isolated_production_lifecycle_wl1() {
    use crate::modules::runtime::{bundled, RuntimeHandle};
    use serde_json::json;
    use std::io::Write;
    let token = native::current_identity().unwrap();
    assert!(!token.elevated);
    assert_eq!(token.sid, std::env::var("OCXD024_ACCOUNT_SID").unwrap());
    let profile = platform::home_dir().unwrap();
    assert!(profile
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("ocxw1d"));
    assert!(!crate::modules::test_sandbox::enabled());
    let input = PathBuf::from(std::env::var_os("OCXD024_NATIVE_INPUT").unwrap());
    let evidence = PathBuf::from(std::env::var_os("OCXD024_NATIVE_EVIDENCE").unwrap());
    let event = |name: &str, value: serde_json::Value| {
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(evidence.join("wl1-events.jsonl"))
            .unwrap();
        writeln!(f, "{}", json!({"event":name,"facts":value})).unwrap();
        f.sync_all().unwrap();
    };
    event(
        "hypothesis",
        json!({"sid":token.sid,"session":token.session_id,"elevated":false,"profile":profile,"scope":"actual production command and status; normal native exit distinct from client recovery"}),
    );
    let base = profile.join("wl1 native");
    let data = base.join("data/desktop");
    let root = base.join("I 空格 & !");
    let home = base.join("custom H 雪");
    assert!(!base.exists());
    for p in [&data, &root, &home] {
        platform::create_private_dir_all(p, 0o700).unwrap()
    }
    crate::modules::data_root::initialize(&data).unwrap();
    let descriptor = fs::read(input.join("runtime-bundle.manifest.json")).unwrap();
    assert_eq!(
        hash::sha256_hex(&descriptor),
        "42539a22dde96977d7575077d3e27e4537fe2794a46c07c565a73cedb7a11a1a"
    );
    let bundle = input.join("runtime-bundle-0.2.24-win32-x64.tar.gz");
    assert_eq!(fs::metadata(&bundle).unwrap().len(), 274033721);
    assert_eq!(
        hash::sha256_file(&bundle).unwrap(),
        "14ef6025a9554e9b37ae2bce0c32d6206a4f82ccacb3d07ade20d5e3adaacba7"
    );
    bundled::versioned::provision(
        &root,
        &data,
        &bundle,
        &descriptor,
        "42539a22dde96977d7575077d3e27e4537fe2794a46c07c565a73cedb7a11a1a",
    )
    .unwrap();
    let runtime: SharedRuntimeExecutable = RuntimeHandle::initialize_versioned(&data, &root);
    let _failure_guard = TestFailureGuard {
        runtime: runtime.clone(),
        home: home.clone(),
        evidence: evidence.clone(),
        sid: token.sid.clone(),
    };
    let context = crate::state::ProcessContext {
        runtime: runtime.clone(),
        working_directory: profile.clone(),
        opencodex_home: home.clone(),
    };
    let clients = [
        crate::modules::process::client_home(&home).join("config.toml"),
        crate::modules::process::client_home(&home).join("auth.json"),
        profile.join(".grok/settings.json"),
    ];
    for (n, p) in clients.iter().enumerate() {
        platform::create_private_dir_all(p.parent().unwrap(), 0o700).unwrap();
        let mut f = platform::create_new_private_file(p, 0o600).unwrap();
        f.write_all([b"# synthetic wl1 client config\n".as_slice(), b"{}", b"{}"][n])
            .unwrap();
    }
    let snapshot = || client_snapshot(&profile);
    let before = snapshot();
    event("clients-before", before.clone());
    let runner =
        Mutex::new(crate::infrastructure::process_runner::ControlledProcessRunner::new(&profile));
    let log = crate::infrastructure::runtime_log::RuntimeLog::new(&data);
    let run = |action| {
        let at = Instant::now();
        let result = crate::commands::process_action_with_runner(
            crate::types::process_action::ProcessActionRequest {
                action,
                confirm: true,
            },
            &runner,
            &context,
            &log,
            None,
        );
        event(
            "production-action",
            json!({"action":action,"elapsedMs":at.elapsed().as_millis(),"result":result.as_ref().ok(),"error":result.as_ref().err().map(ToString::to_string)}),
        );
        result
    };
    let started = run(LifecycleAction::Start);
    if let Ok(entry) = slot(&runtime, &home, false) {
        if let Ok(mut locked) = entry.owner.try_lock() {
            if let Some(owner) = locked.as_mut() {
                let state = owner.native.family_state();
                event(
                    "post-start-native-diagnostic",
                    json!({"stage":owner.stage,"snapshot":state.as_ref().ok().map(|s|json!({"total":s.total_processes,"active":s.active_processes,"retained":s.retained_members.len()})),"error":state.err().map(|e|e.to_string())}),
                );
            }
        }
    }
    event("clients-ready-or-failure", snapshot());
    let started_ok = started
        .as_ref()
        .is_ok_and(|r| r.result == Some(LifecycleResult::Started));
    let environment = crate::modules::process::EnvironmentPolicy {
        home: Some(profile.clone().into_os_string()),
        opencodex_home: home.clone(),
        ..Default::default()
    };
    let source = crate::infrastructure::status_source::OfficialStatusSource::new(
        runtime.clone(),
        &profile,
        environment,
    )
    .with_data_root(data.clone());
    let statuses = std::thread::scope(|s| {
        s.spawn(|| {
            tauri::async_runtime::block_on(async {
                let mut results = vec![];
                for _ in 0..3 {
                    use crate::modules::status::StatusSource;
                    let at = Instant::now();
                    let result = source.fetch();
                    results
                        .push(json!({"elapsedMs":at.elapsed().as_millis(),"result":result.ok()}));
                }
                results
            })
        })
        .join()
        .unwrap()
    });
    event("status-samples", json!(statuses));
    if started_ok {
        let entry = slot(&runtime, &home, false).unwrap();
        let mut locked = entry.owner.lock().unwrap();
        let owner = locked.as_mut().unwrap();
        let (pid, port, digest) = owner.service.clone().unwrap();
        let mut refused = vec![];
        for (label, p, n, d) in [
            ("wrong-pid", pid.wrapping_add(1), port, digest.clone()),
            ("wrong-port", pid, port.wrapping_add(1), digest.clone()),
            ("wrong-record", pid, port, "0".repeat(64)),
        ] {
            refused.push(json!({"case":label,"refused":owner.live(p,n,&d,Instant::now()+Duration::from_secs(5)).is_err()}));
        }
        event("native-binding-negatives", json!(refused));
        assert!(refused.iter().all(|v| v["refused"] == true));
    }
    event("clients-pre-stop", snapshot());
    let stopped = run(LifecycleAction::Stop);
    let normal = stopped.is_ok();
    event("clients-stopped-or-failure", snapshot());
    let restart = run(LifecycleAction::Restart);
    let second = run(LifecycleAction::Start);
    event(
        "native-vs-restoration",
        json!({"started":started_ok,"nativeStopped":normal,"fullStop":stopped.as_ref().is_ok_and(|r|r.result==Some(LifecycleResult::Stopped)),"restartStarted":restart.as_ref().is_ok_and(|r|r.result==Some(LifecycleResult::Started)),"secondStarted":second.as_ref().is_ok_and(|r|r.result==Some(LifecycleResult::Started)),"declaredSyntheticClientsUnchanged":snapshot()==before,"managerRestartContinuityVerified":false}),
    );
    let mut clean = false;
    if let Ok(slot) = slot(&runtime, &home, false) {
        if let Ok(mut owner) = slot.owner.try_lock() {
            if let Some(owner) = owner.as_mut() {
                event("owner-diagnostic-stage", json!({"stage":owner.stage}));
                if let Ok(state) = owner.native.family_state() {
                    clean = state.complete_exit();
                    event(
                        "final-native-state",
                        json!({"completeExit":clean,"active":state.active_processes,"total":state.total_processes,"retained":state.retained_members.iter().map(|(p,s)|json!({"pid":p.pid,"filetime":p.creation_filetime,"image":p.executable,"state":format!("{s:?}")})).collect::<Vec<_>>()}),
                    );
                }
                if !clean {
                    let cleanup = owner
                        .native
                        .force_owned_cleanup(Instant::now() + Duration::from_secs(5));
                    clean = cleanup
                        .as_ref()
                        .is_ok_and(|r| r.final_state.complete_exit());
                    event(
                        "explicit-test-only-failure-cleanup",
                        json!({"forced":true,"completeExit":clean,"ordinaryStopSuccess":false}),
                    );
                }
            }
        }
    }
    fs::write(evidence.join("wl1-final-owner.json"),serde_json::to_vec(&json!({"sid":token.sid,"safeToRemoveTestIdentity":clean,"nativeStopped":normal,"allAccepted":false})).unwrap()).unwrap();
    assert!(
        started_ok,
        "production Start failed; exact owner retained until explicit failure cleanup"
    );
    assert!(normal, "native Stop proof incomplete");
    assert!(statuses.iter().all(|s| s["result"]["status"] == "running"));
}
