#![cfg(windows)]

// Compile the production sources in this test crate so the unregistered
// launch helper is available only under cfg(test).
#[path = "../../../apps/desktop/tauri/src/infrastructure/windows_official_runtime024/mod.rs"]
mod backend;
#[path = "../../../apps/desktop/tauri/src/infrastructure/client_home.rs"]
mod client_home;

use backend::*;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::{self, File},
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{ERROR_ACCESS_DENIED, FILETIME, WAIT_OBJECT_0, WAIT_TIMEOUT},
    Security::{
        InitializeAcl, InitializeSecurityDescriptor, SetKernelObjectSecurity,
        SetSecurityDescriptorDacl, ACL, ACL_REVISION, DACL_SECURITY_INFORMATION,
        SECURITY_DESCRIPTOR,
    },
    Storage::FileSystem::WRITE_DAC,
    System::{
        SystemServices::SECURITY_DESCRIPTOR_REVISION,
        Threading::{
            GetExitCodeProcess, GetProcessTimes, OpenProcess, TerminateProcess,
            WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
            PROCESS_TERMINATE,
        },
    },
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture {
    root: PathBuf,
    home: Option<PinnedDirectory>,
    out: Option<File>,
    err: Option<File>,
    executable: PathBuf,
    preserve_on_failure: bool,
}
impl Fixture {
    fn new() -> Self {
        Self::new_in(&std::env::temp_dir(), "fixture.exe")
    }

    fn new_in(parent: &Path, image_name: &str) -> Self {
        let root = parent.join(format!(
            "ocxd024-process-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("profile 雪")).unwrap();
        let executable = root.join(image_name);
        fs::copy(env!("CARGO_BIN_EXE_native024-fixture"), &executable).unwrap();
        let home = create_private_directory(&root.join("home")).unwrap();
        let out = File::create(root.join("stdout.log")).unwrap();
        let err = File::create(root.join("stderr.log")).unwrap();
        Self {
            root,
            home: Some(home),
            out: Some(out),
            err: Some(err),
            executable,
            preserve_on_failure: false,
        }
    }
    fn launch(&self, args: &[OsString]) -> Guarded {
        self.launch_with(args, |spec| {
            OwnedRuntime::create_suspended(spec, Instant::now() + Duration::from_secs(30))
        })
    }

    fn launch_with<E: std::fmt::Debug>(
        &self,
        args: &[OsString],
        create: impl FnOnce(LaunchSpec<'_>) -> Result<OwnedRuntime, E>,
    ) -> Guarded {
        let mut env = BTreeMap::new();
        env.insert("SystemRoot".into(), std::env::var_os("SystemRoot").unwrap());
        env.insert("PATH".into(), std::env::var_os("PATH").unwrap());
        env.insert("HOME".into(), "must-be-overridden".into());
        env.insert("userprofile".into(), "must-be-overridden".into());
        env.insert("opencodex_home".into(), "must-be-overridden".into());
        env.insert("codex_home".into(), "must-be-overridden".into());
        let runtime = create(LaunchSpec {
            executable: &self.executable,
            arguments: args,
            working_directory: &self.root,
            user_profile: &self.root.join("profile 雪"),
            opencodex_home: self.home.as_ref().unwrap().path(),
            environment: &env,
            stdout: self.out.as_ref().unwrap(),
            stderr: self.err.as_ref().unwrap(),
        });
        Guarded(runtime.unwrap())
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.home.take();
        self.out.take();
        self.err.take();
        if self.preserve_on_failure && std::thread::panicking() {
            eprintln!("failed fixture retained: {}", self.root.display());
            return;
        }
        if let Err(e) = fs::remove_dir_all(&self.root) {
            if std::thread::panicking() {
                eprintln!("separate fixture cleanup failed: {e}");
            } else {
                panic!("exact fixture cleanup failed: {e}");
            }
        }
    }
}
struct Guarded(OwnedRuntime);
impl Drop for Guarded {
    fn drop(&mut self) {
        if !self
            .0
            .family_state()
            .map(|s| s.complete_exit())
            .unwrap_or(false)
        {
            eprintln!("test-only separate forced cleanup after incomplete case");
            self.0
                .force_owned_cleanup(Instant::now() + Duration::from_secs(3))
                .expect("owned test cleanup");
        }
    }
}
fn wait_file(path: &Path) {
    let end = Instant::now() + Duration::from_secs(5);
    while !path.exists() {
        assert!(Instant::now() < end, "test marker missing");
        std::thread::sleep(Duration::from_millis(5));
    }
}
#[test]
fn wl2_retained_command_parent_and_raw_query_exits() {
    let f = Fixture::new();
    let done = f.root.join("query-result");
    let release = f.root.join("query-release");
    let mut runtime = f.launch(&[
        "wl2-queries".into(),
        done.as_os_str().into(),
        release.as_os_str().into(),
    ]);
    let root_pid = runtime.0.binding().process.pid;
    runtime.0.resume().unwrap();
    wait_file(&done);
    let outcomes = fs::read_to_string(&done).unwrap();
    // This independent fixture is not the official source/call-site. Even a
    // perfectly captured query here must not receive a production role proof.
    let mut captured = 0;
    for row in outcomes.lines() {
        let pid: u32 = row.split_whitespace().next().unwrap().parse().unwrap();
        match runtime.0.captured_command(pid) {
            Ok(c) => {
                assert_eq!(c.parent.pid, root_pid);
                assert!(!c.raw_command_line.is_empty());
                assert!(c.argv.len() >= 3);
                println!("original query native argv parent={} FILETIME={} argv={:?} rawOutcome={row}; role=Unknown(no official source)", c.parent.pid, c.parent.creation_filetime, c.argv);
                captured += 1;
            }
            Err(e) => println!("original query role=Unknown rawOutcome={row} captureFailure={e}"),
        }
    }
    assert!(runtime.0.captured_command(std::process::id()).is_err());
    fs::write(&release, b"normal fixture release").unwrap();
    let final_state = runtime
        .0
        .wait_normal_exit(Instant::now() + Duration::from_secs(3))
        .unwrap();
    assert!(final_state.complete_exit());
    for row in outcomes.lines() {
        let fields: Vec<_> = row.split_whitespace().collect();
        let pid: u32 = fields[0].parse().unwrap();
        let expected: u32 = fields[2].parse().unwrap();
        let actual = final_state
            .retained_members
            .iter()
            .find(|(p, _)| p.pid == pid)
            .unwrap()
            .1;
        assert_eq!(actual, ProcessState::Exited { code: expected });
    }
    println!("captured={captured}/2; no diagnostic normal-exit exception issued");
    assert_eq!(
        captured, 2,
        "short-lived argv capture must be proven before production roles"
    );
}
#[test]
fn short_lived_job_history_is_retained_or_explicitly_unknown_never_invented() {
    let f = Fixture::new();
    let completed = f.root.join("burst-complete");
    let release = f.root.join("release");
    let mut runtime = f.launch(&[
        "burst".into(),
        completed.as_os_str().into(),
        release.as_os_str().into(),
    ]);
    runtime.0.resume().unwrap();
    wait_file(&completed);
    let observed = runtime.0.family_state();
    match &observed {
        Ok(s) => {
            println!(
                "burst history retained: total={} retained={} active={}",
                s.total_processes,
                s.retained_members.len(),
                s.active_processes
            );
            assert_eq!(s.total_processes as usize, s.retained_members.len() + 1);
            assert!(!s.complete_exit());
        }
        Err(e) => println!(
            "burst history remains explicitly unknown: kind={:?} error={}",
            e.kind(),
            e
        ),
    }
    fs::write(&release, b"explicit normal fixture release").unwrap();
    if observed.is_ok() {
        match runtime
            .0
            .wait_normal_exit(Instant::now() + Duration::from_secs(3))
        {
            Ok(s) => {
                assert_eq!(s.total_processes as usize, s.retained_members.len() + 1);
                assert!(s.complete_exit());
                println!("all retained burst members normally exited");
            }
            Err(e) => println!("burst final history unknown, no normal proof: {}", e),
        }
    }
}
#[test]
fn system_helper_job_history_requires_observed_original_image_and_exit() {
    let f = Fixture::new();
    let done = f.root.join("done");
    let release = f.root.join("release");
    let mut runtime = f.launch(&[
        "system-child".into(),
        done.as_os_str().into(),
        release.as_os_str().into(),
    ]);
    runtime.0.resume().unwrap();
    wait_file(&done);
    let observed = runtime.0.family_state();
    match &observed {
        Ok(s) => println!(
            "system helper retained: total={} retained={}",
            s.total_processes,
            s.retained_members.len()
        ),
        Err(e) => println!("system helper proof refused: {}", e),
    }
    fs::write(release, b"normal root release").unwrap();
    let final_state = runtime
        .0
        .wait_normal_exit(Instant::now() + Duration::from_secs(3))
        .unwrap();
    assert!(final_state.complete_exit());
    assert_eq!(
        final_state.total_processes as usize,
        final_state.retained_members.len() + 1
    );
}
#[test]
fn suspended_binding_and_original_nonzero_exit() {
    let f = Fixture::new();
    let mut r = f.launch(&["exit".into(), "7".into()]);
    assert_eq!(r.0.root_state().unwrap(), ProcessState::Running);
    let good = r.0.binding().clone();
    println!("native root binding before resume: {good:?}");
    assert_eq!(good.process.token, current_identity().unwrap());
    assert_eq!(good.home_id, f.home.as_ref().unwrap().identity());
    for kind in 0..4 {
        let mut bad = good.clone();
        match kind {
            0 => bad.process.pid += 1,
            1 => bad.process.creation_filetime += 1,
            2 => bad.process.token.sid.push_str("-wrong"),
            _ => bad.home = f.root.join("other"),
        };
        assert!(r.0.verify_binding(&bad).is_err());
    }
    r.0.resume().unwrap();
    assert!(r.0.resume().is_err());
    let exit =
        r.0.wait_normal_exit(Instant::now() + Duration::from_secs(5))
            .unwrap();
    assert_eq!(exit.root, ProcessState::Exited { code: 7 });
    assert!(exit.complete_exit());
    println!("original exit through retained handles: {exit:?}");
    assert!(
        r.0.wait_normal_exit(Instant::now() - Duration::from_millis(1))
            .is_err(),
        "late observation cannot extend caller deadline"
    );
    drop(r);
    drop(f);
}
#[test]
fn team88_selected_image_blocks_idle_before_resume() {
    let profile = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
    let fixture = Fixture::new_in(&profile, "ocxd024-team88-suspended-fixture.exe");
    let root = fixture.root.clone();
    let program = PinnedDirectory::open(&root).unwrap();
    let images = [fixture.executable.as_path()];
    let prove_idle =
        || require_images_idle(&program, &images, Instant::now() + Duration::from_secs(5));
    prove_idle().expect("selected fixture image should be idle before creation");

    let marker = root.join("child-entry");
    let mut child = fixture.launch(&["env".into(), marker.as_os_str().into(), "team88".into()]);
    let pid = child.0.binding().process.pid;
    assert_eq!(child.0.root_state().unwrap(), ProcessState::Running);
    assert!(!marker.exists(), "child user code ran before resume");
    assert!(!tcp_listeners()
        .unwrap()
        .iter()
        .any(|listener| listener.pid == pid));

    let started = Instant::now();
    let error = prove_idle().expect_err("selected suspended image was incorrectly considered idle");
    let elapsed = started.elapsed();
    println!("suspended selected image pid={pid} elapsed={elapsed:?} error={error:?}");
    assert!(elapsed < Duration::from_secs(5));
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(
        error.to_string(),
        "active or ambiguous selected runtime process"
    );
    assert!(!marker.exists(), "idle proof resumed the child");

    child.0.resume().unwrap();
    let exited = child
        .0
        .wait_normal_exit(Instant::now() + Duration::from_secs(5))
        .unwrap();
    assert!(exited.complete_exit());
    assert_eq!(exited.root, ProcessState::Exited { code: 0 });
    assert!(marker.is_file());
    prove_idle().expect("selected image should be idle after normal fixture exit");
    drop(child);
    drop(program);
    drop(fixture);
    assert!(!root.exists(), "fixture directory survived cleanup");
    println!(
        "fixture exited normally and directory removed: {}",
        root.display()
    );
}

#[test]
fn team88_same_name_requires_verified_outside_image_to_exclude_process() {
    const IMAGE: &str = "ocxd024-team88-same-name-fixture.exe";
    let profile = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
    let selected = Fixture::new_in(&profile, IMAGE);
    let outside = Fixture::new_in(&profile, IMAGE);
    let program = PinnedDirectory::open(&selected.root).unwrap();
    let images = [selected.executable.as_path()];
    let prove_idle =
        |started| require_images_idle(&program, &images, started + Duration::from_secs(5));

    let marker = outside.root.join("child-entry");
    let mut different_file =
        outside.launch(&["env".into(), marker.as_os_str().into(), "team88".into()]);
    assert_eq!(
        different_file.0.root_state().unwrap(),
        ProcessState::Running
    );
    let started = Instant::now();
    prove_idle(started).expect("independent copy outside the program root should not block idle");
    println!(
        "outside copy pid={} idle elapsed={:?}",
        different_file.0.binding().process.pid,
        started.elapsed()
    );
    assert_eq!(
        different_file.0.root_state().unwrap(),
        ProcessState::Running
    );
    assert!(!marker.exists());
    different_file.0.resume().unwrap();
    let exited = different_file
        .0
        .wait_normal_exit(Instant::now() + Duration::from_secs(5))
        .unwrap();
    assert_eq!(exited.root, ProcessState::Exited { code: 0 });
    assert!(exited.complete_exit());
    drop(different_file);

    let nested = Fixture::new_in(&selected.root, IMAGE);
    let marker = nested.root.join("child-entry");
    let mut inside = nested.launch(&["env".into(), marker.as_os_str().into(), "team88".into()]);
    assert_eq!(inside.0.root_state().unwrap(), ProcessState::Running);
    let started = Instant::now();
    let error =
        prove_idle(started).expect_err("different file within the program root must block idle");
    println!(
        "inside copy pid={} refused elapsed={:?} error={error:?}",
        inside.0.binding().process.pid,
        started.elapsed()
    );
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(
        error.to_string(),
        "active or ambiguous selected runtime process"
    );
    assert!(!marker.exists());
    inside.0.resume().unwrap();
    let exited = inside
        .0
        .wait_normal_exit(Instant::now() + Duration::from_secs(5))
        .unwrap();
    assert_eq!(exited.root, ProcessState::Exited { code: 0 });
    assert!(exited.complete_exit());
    drop(inside);
    let roots = [
        selected.root.clone(),
        outside.root.clone(),
        nested.root.clone(),
    ];
    drop(nested);
    drop(program);
    drop(selected);
    drop(outside);
    assert!(roots.iter().all(|root| !root.exists()));
    println!("both fixture processes exited normally and their directories were removed");
}

#[test]
fn team88_unqueryable_same_name_blocks_idle() {
    const IMAGE: &str = "ocxd024-team88-query-denied-fixture.exe";
    let profile = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
    let selected = Fixture::new_in(&profile, IMAGE);
    let outside = Fixture::new_in(&profile, IMAGE);
    let program = PinnedDirectory::open(&selected.root).unwrap();
    let images = [selected.executable.as_path()];
    let prove_idle =
        |started| require_images_idle(&program, &images, started + Duration::from_secs(5));
    let marker = outside.root.join("child-entry");
    let mut child = outside.launch(&["env".into(), marker.as_os_str().into(), "team88".into()]);
    let pid = child.0.binding().process.pid;
    prove_idle(Instant::now()).expect("queryable outside copy should allow idle");

    // Change only this suspended fixture's process DACL. Its original Job and
    // process handles remain available for bounded cleanup even after denial.
    let raw = unsafe { OpenProcess(WRITE_DAC, 0, pid) };
    assert!(!raw.is_null(), "{}", io::Error::last_os_error());
    let process = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut acl = ACL::default();
    let mut descriptor = SECURITY_DESCRIPTOR::default();
    let descriptor = (&mut descriptor as *mut SECURITY_DESCRIPTOR).cast();
    assert_ne!(
        unsafe { InitializeAcl(&mut acl, std::mem::size_of::<ACL>() as u32, ACL_REVISION) },
        0,
        "{}",
        io::Error::last_os_error()
    );
    assert_ne!(
        unsafe { InitializeSecurityDescriptor(descriptor, SECURITY_DESCRIPTOR_REVISION) },
        0,
        "{}",
        io::Error::last_os_error()
    );
    assert_ne!(
        unsafe { SetSecurityDescriptorDacl(descriptor, 1, &acl, 0) },
        0,
        "{}",
        io::Error::last_os_error()
    );
    assert_ne!(
        unsafe {
            SetKernelObjectSecurity(
                process.as_raw_handle(),
                DACL_SECURITY_INFORMATION,
                descriptor,
            )
        },
        0,
        "{}",
        io::Error::last_os_error()
    );

    let started = Instant::now();
    let error = prove_idle(started).expect_err("unqueryable same-named image must block idle");
    let elapsed = started.elapsed();
    println!("unqueryable outside copy pid={pid} elapsed={elapsed:?} error={error:?}");
    assert_eq!(error.raw_os_error(), Some(ERROR_ACCESS_DENIED as i32));
    assert!(elapsed < Duration::from_secs(5));
    assert_eq!(child.0.root_state().unwrap(), ProcessState::Running);
    assert!(!marker.exists(), "idle proof resumed the fixture");
    assert!(!tcp_listeners()
        .unwrap()
        .iter()
        .any(|listener| listener.pid == pid));

    let cleanup = child
        .0
        .force_owned_cleanup(Instant::now() + Duration::from_secs(3))
        .unwrap();
    assert!(cleanup.forced);
    assert_eq!(cleanup.final_state.root, ProcessState::Exited { code: 242 });
    drop(process);
    drop(child);
    prove_idle(Instant::now()).expect("fixture exit should restore idle");
    let roots = [selected.root.clone(), outside.root.clone()];
    drop(program);
    drop(selected);
    drop(outside);
    assert!(roots.iter().all(|root| !root.exists()));
    println!("fixture-only forced cleanup reaped pid={pid} and removed both directories");
}

struct WaitingHost(Child);

impl Drop for WaitingHost {
    fn drop(&mut self) {
        // On observer failure, the host reaches its own deadline and cleans up.
        if let Err(error) = self.0.wait() {
            eprintln!("could not reap test host: {error}");
        }
    }
}

struct SuspendedFixtureCleanup(OwnedHandle);

impl SuspendedFixtureCleanup {
    fn retain(pid: u32, expected_filetime: u64) -> Self {
        let handle = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE,
                0,
                pid,
            )
        };
        assert!(!handle.is_null(), "{}", io::Error::last_os_error());
        let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
        let mut created = FILETIME::default();
        let mut exited = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        assert_ne!(
            unsafe {
                GetProcessTimes(
                    handle.as_raw_handle(),
                    &mut created,
                    &mut exited,
                    &mut kernel,
                    &mut user,
                )
            },
            0,
            "{}",
            io::Error::last_os_error()
        );
        let filetime = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
        assert_eq!(
            filetime, expected_filetime,
            "test process generation changed"
        );
        Self(handle)
    }

    fn terminate(&self) -> io::Result<()> {
        let handle = self.0.as_raw_handle();
        match unsafe { WaitForSingleObject(handle, 0) } {
            WAIT_OBJECT_0 => return Ok(()),
            WAIT_TIMEOUT => {}
            _ => return Err(io::Error::last_os_error()),
        }
        if unsafe { TerminateProcess(handle, 242) } == 0 {
            return Err(io::Error::last_os_error());
        }
        match unsafe { WaitForSingleObject(handle, 3000) } {
            WAIT_OBJECT_0 => Ok(()),
            WAIT_TIMEOUT => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "test cleanup deadline",
            )),
            _ => Err(io::Error::last_os_error()),
        }
    }
}

impl Drop for SuspendedFixtureCleanup {
    fn drop(&mut self) {
        if let Err(error) = self.terminate() {
            eprintln!("test-only retained child cleanup failed: {error}");
        }
    }
}

#[test]
fn team88_suspended_image_blocks_idle_after_abrupt_host_exit() {
    const CASE: &str = "team88_suspended_image_blocks_idle_after_abrupt_host_exit";
    const HOST_ROOT: &str = "OCXD024_TEAM88_TEST_HOST_ROOT";
    const REFUSAL_PHASE: &str = "OCXD024_TEAM88_TEST_REFUSAL_PHASE";
    const IMAGE: &str = "ocxd024-team88-orphan-fixture.exe";

    if let Some(root) = std::env::var_os(HOST_ROOT) {
        let root = PathBuf::from(root);
        let image = root.join(IMAGE);
        let program = PinnedDirectory::open(&root).unwrap();
        let host_pid = std::process::id();
        let stdout_path = root.join(format!("host-{host_pid}.stdout"));
        let stderr_path = root.join(format!("host-{host_pid}.stderr"));
        let started = Instant::now();
        let launch = || -> Result<Guarded, CreateSuspendedError> {
            require_images_idle(&program, &[&image], started + Duration::from_secs(5))?;
            let stdout = File::create_new(&stdout_path)?;
            let stderr = File::create_new(&stderr_path)?;
            let args = [
                "env".into(),
                root.join("child-entry").into_os_string(),
                "team88".into(),
            ];
            let env =
                BTreeMap::from([("SystemRoot".into(), std::env::var_os("SystemRoot").unwrap())]);
            OwnedRuntime::create_suspended(
                LaunchSpec {
                    executable: &image,
                    arguments: &args,
                    working_directory: &root,
                    user_profile: &root.join("profile 雪"),
                    opencodex_home: &root.join("home"),
                    environment: &env,
                    stdout: &stdout,
                    stderr: &stderr,
                },
                started + Duration::from_secs(30),
            )
            .map(Guarded)
        };
        let launched = launch();
        if let Ok(phase) = std::env::var(REFUSAL_PHASE) {
            let error = match launched {
                Err(CreateSuspendedError::NotCreated(error)) => error,
                Err(error) => panic!("{phase}: unexpected creation outcome: {error:?}"),
                Ok(_runtime) => panic!("{phase}: second host created a child"),
            };
            let elapsed = started.elapsed();
            println!("{phase}: host={host_pid} refused before creation in {elapsed:?}: {error}");
            assert!(elapsed < Duration::from_secs(5));
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
            assert_eq!(
                error.to_string(),
                "active or ambiguous selected runtime process"
            );
            assert!(!stdout_path.exists());
            assert!(!stderr_path.exists());
            return;
        }

        let ready = root.join("host-ready");
        let pending = root.join("host-ready.tmp");
        let runtime = launched.expect("first host must create exactly one suspended child");
        let child = &runtime.0.binding().process;
        // Only the test supervisor reads this receipt. Both launch hosts use
        // the image check without any product launch record.
        fs::write(
            &pending,
            format!("{}\n{}", child.pid, child.creation_filetime),
        )
        .unwrap();
        fs::rename(pending, ready).unwrap();
        std::thread::sleep(Duration::from_secs(10));
        panic!("observer did not terminate test host before its deadline");
    }

    let profile = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
    let observer = Fixture::new_in(&profile, IMAGE);
    let root = observer.root.clone();
    let mut host = WaitingHost(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", CASE, "--nocapture"])
            .env(HOST_ROOT, &root)
            .spawn()
            .unwrap(),
    );
    let ready = root.join("host-ready");
    wait_file(&ready);
    let record = fs::read_to_string(ready).unwrap();
    let mut fields = record.lines();
    let pid = fields.next().unwrap().parse().unwrap();
    let filetime = fields.next().unwrap().parse().unwrap();
    let cleanup = SuspendedFixtureCleanup::retain(pid, filetime);
    let host_pid = host.0.id();
    let image = root.join(IMAGE);
    let program = PinnedDirectory::open(&root).unwrap();
    let prove_refused = |phase| {
        let mut contender = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", CASE, "--nocapture"])
            .env(HOST_ROOT, &root)
            .env(REFUSAL_PHASE, phase)
            .spawn()
            .unwrap();
        assert_ne!(contender.id(), host_pid);
        assert!(
            contender.wait().unwrap().success(),
            "{phase}: contender failed"
        );
        println!("{phase}: original child pid={pid} filetime={filetime}");
        assert!(
            !root.join("child-entry").exists(),
            "child ran before resume"
        );
        for record in ["ocx.pid", "runtime-port.json"] {
            assert!(
                !root.join("home").join(record).exists(),
                "unexpected {record}"
            );
        }
        assert!(!tcp_listeners()
            .unwrap()
            .iter()
            .any(|listener| listener.pid == pid));
    };
    prove_refused("host active");
    assert!(
        host.0.try_wait().unwrap().is_none(),
        "first host exited early"
    );
    host.0.kill().unwrap();
    let exit = host.0.wait().unwrap();
    assert!(!exit.success(), "test host did not exit abnormally");
    println!("host pid={host_pid} terminated, exit={:?}", exit.code());
    assert_eq!(
        unsafe { WaitForSingleObject(cleanup.0.as_raw_handle(), 0) },
        WAIT_TIMEOUT,
        "suspended fixture did not survive the test host exit"
    );
    prove_refused("host exited");
    cleanup.terminate().expect("forced fixture cleanup");
    require_images_idle(&program, &[&image], Instant::now() + Duration::from_secs(5))
        .expect("selected image should be idle after fixture cleanup");
    drop(cleanup);
    drop(program);
    drop(host);
    drop(observer);
    assert!(!root.exists(), "fixture directory survived cleanup");
    println!("forced fixture cleanup complete: {}", root.display());
}

#[test]
fn team88_pending_refuses_successor_after_host_exits_before_creation() {
    const CASE: &str = "team88_pending_refuses_successor_after_host_exits_before_creation";
    const HOST_ROOT: &str = "OCXD024_TEAM88_PENDING_NO_CREATION_HOST_ROOT";
    const IMAGE: &str = "ocxd024-team88-pending-no-creation.exe";
    const INTERRUPTED: i32 = 73;

    if let Some(root) = std::env::var_os(HOST_ROOT) {
        let root = PathBuf::from(root);
        let data = PinnedDirectory::open_private(&root.join("desktop")).unwrap();
        let home = PinnedDirectory::open_private(&root.join("registered-home")).unwrap();
        let program = PinnedDirectory::open(&root).unwrap();
        let started = Instant::now();
        let deadline = started + Duration::from_secs(30);
        let mut registration = Registration::open(&data, &home, &program, deadline).unwrap();
        assert_eq!(
            registration.begin(RegistrationState::Fresh, deadline).unwrap().generation(),
            1
        );
        println!(
            "host pid={} persisted Pending(1) in {:?} before process creation",
            std::process::id(),
            started.elapsed()
        );
        // Skip destructors at the boundary between registration and creation.
        std::process::exit(INTERRUPTED);
    }

    let profile = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
    let mut fixture = Fixture::new_in(&profile, IMAGE);
    fixture.preserve_on_failure = true;
    let root = fixture.root.clone();
    let data = create_private_directory(&root.join("desktop")).unwrap();
    let program = PinnedDirectory::open(&root).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let home =
        Registration::provision_home(&data, &root.join("registered-home"), &program, deadline)
            .unwrap();
    assert_eq!(
        Registration::observe(&data, &home, &program, deadline).unwrap(),
        RegistrationState::Fresh
    );

    let mut host = WaitingHost(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", CASE, "--nocapture"])
            .env(HOST_ROOT, &root)
            .spawn()
            .unwrap(),
    );
    let host_pid = host.0.id();
    assert_eq!(
        host.0.wait().unwrap().code(),
        Some(INTERRUPTED),
        "host did not reach the durable pre-creation checkpoint"
    );

    let started = Instant::now();
    let deadline = started + Duration::from_secs(5);
    let mut successor = Registration::open(&data, &home, &program, deadline).unwrap();
    let refusal = successor.begin(RegistrationState::Fresh, deadline).unwrap_err();
    assert_eq!(refusal.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(refusal.to_string(), "unresolved registration");
    drop(successor);
    assert_eq!(
        Registration::observe(&data, &home, &program, deadline).unwrap(),
        RegistrationState::Pending(1)
    );
    let elapsed = started.elapsed();
    assert!(elapsed < Duration::from_secs(5));
    println!("host={host_pid} exit={INTERRUPTED}; successor refused in {elapsed:?}: {refusal}");

    require_images_idle(&program, &[&fixture.executable], deadline).unwrap();
    for record in ["ocx.pid", "runtime-port.json"] {
        assert!(!home.path().join(record).exists(), "unexpected {record}");
    }
    drop(home);
    drop(program);
    drop(data);
    drop(fixture);
    assert!(!root.exists(), "fixture directory survived cleanup");
    println!(
        "fixture image idle, runtime records absent; removed {}",
        root.display()
    );
}

#[test]
fn team88_pending_refuses_successor_after_admitted_runtime_outlives_host() {
    pending_refuses_successor_after_job_admission(
        "team88_pending_refuses_successor_after_admitted_runtime_outlives_host",
        InterruptedLaunch::AfterResume,
    );
}

#[test]
fn team88_pending_refuses_successor_after_host_exits_before_resume() {
    pending_refuses_successor_after_job_admission(
        "team88_pending_refuses_successor_after_host_exits_before_resume",
        InterruptedLaunch::BeforeResume,
    );
}

#[test]
fn team88_pending_refuses_successor_after_ready_runtime_outlives_host() {
    pending_refuses_successor_after_job_admission(
        "team88_pending_refuses_successor_after_ready_runtime_outlives_host",
        InterruptedLaunch::AfterListenersReady,
    );
}

#[test]
fn team88_closed_is_visible_after_normal_exit_and_host_exit() {
    const CASE: &str = "team88_closed_is_visible_after_normal_exit_and_host_exit";
    const HOST_ROOT: &str = "OCXD024_TEAM88_NORMAL_EXIT_HOST_ROOT";
    const IMAGE: &str = "ocxd024-team88-normal-exit.exe";

    if let Some(root) = std::env::var_os(HOST_ROOT) {
        let root = PathBuf::from(root);
        let data = PinnedDirectory::open_private(&root.join("desktop")).unwrap();
        let home = PinnedDirectory::open_private(&root.join("registered-home")).unwrap();
        let program = PinnedDirectory::open(&root).unwrap();
        let start = Instant::now();
        let deadline = start + Duration::from_secs(30);
        let mut registration = Registration::open(&data, &home, &program, deadline).unwrap();
        let launch = registration.begin(RegistrationState::Fresh, deadline).unwrap();
        let generation = launch.generation();
        assert_eq!(generation, 1);

        let image = root.join(IMAGE);
        let ready = root.join("runtime-ports");
        let release = root.join("runtime-release");
        let mut runtime = Guarded(
            registration.create_suspended(
                launch,
                LaunchSpec {
                    executable: &image,
                    arguments: &[
                        "listen".into(),
                        ready.clone().into_os_string(),
                        release.clone().into_os_string(),
                    ],
                    working_directory: &root,
                    user_profile: &root.join("profile 雪"),
                    opencodex_home: home.path(),
                    environment: &BTreeMap::from([(
                        "SystemRoot".into(),
                        std::env::var_os("SystemRoot").unwrap(),
                    )]),
                    stdout: &File::create_new(root.join("runtime.stdout")).unwrap(),
                    stderr: &File::create_new(root.join("runtime.stderr")).unwrap(),
                },
                deadline,
            )
            .unwrap(),
        );
        let pid = runtime.0.binding().process.pid;
        let member = runtime.0.verify_member_image(pid, &image).unwrap();
        assert!(!ready.exists(), "runtime ran before Job verification");
        runtime.0.resume().unwrap();
        wait_file(&ready);
        let original = runtime.0.listeners().unwrap();
        assert_eq!(original.listeners.len(), 2);
        assert!(original.listeners.iter().all(|(_, owner)| owner == &member));
        assert!(original
            .family
            .active_members
            .iter()
            .any(|owner| owner == &member));
        let service = original
            .listeners
            .iter()
            .find(|(listener, _)| listener.family == ListenerFamily::Ipv4)
            .expect("owned IPv4 listener");
        assert!(original
            .listeners
            .iter()
            .any(|(listener, _)| listener.family == ListenerFamily::Ipv6));
        assert!(start.elapsed() < Duration::from_secs(30));
        println!("Pending({generation}); runtime={pid}; original listeners: {original:?}");

        let stop = Instant::now();
        let deadline = stop + Duration::from_secs(10);
        let record = home.path().join("ocx.pid");
        fs::write(&record, pid.to_string()).unwrap();
        fs::write(&release, b"normal exit").unwrap();
        assert_eq!(
            registration
                .record_normal_exit(
                    generation,
                    &mut runtime.0,
                    &original,
                    service.0.port,
                    deadline
                )
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
        fs::remove_file(record).unwrap();
        assert!(registration
            .record_normal_exit(
                generation + 1,
                &mut runtime.0,
                &original,
                service.0.port,
                deadline
            )
            .is_err());
        let exited = registration
            .record_normal_exit(
                generation,
                &mut runtime.0,
                &original,
                service.0.port,
                deadline,
            )
            .expect("normal root exit, complete Job and listener clearance");
        assert!(exited.complete_exit_with_code(0));
        runtime_records_absent(home.path()).expect("both runtime records are absent");
        println!(
            "{exited:?}; both listeners and both records absent; Closed({generation}) in {:?}",
            stop.elapsed()
        );
        return;
    }

    let profile = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
    let mut fixture = Fixture::new_in(&profile, IMAGE);
    fixture.preserve_on_failure = true;
    let root = fixture.root.clone();
    let data = create_private_directory(&root.join("desktop")).unwrap();
    let program = PinnedDirectory::open(&root).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let home =
        Registration::provision_home(&data, &root.join("registered-home"), &program, deadline)
            .unwrap();
    assert_eq!(
        Registration::observe(&data, &home, &program, deadline).unwrap(),
        RegistrationState::Fresh
    );
    let mut host = WaitingHost(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", CASE, "--nocapture"])
            .env(HOST_ROOT, &root)
            .spawn()
            .unwrap(),
    );
    let host_pid = host.0.id();
    assert_eq!(host.0.wait().unwrap().code(), Some(0), "writer host failed");

    let readback = Instant::now();
    let deadline = readback + Duration::from_secs(5);
    assert_eq!(
        Registration::observe(&data, &home, &program, deadline).unwrap(),
        RegistrationState::Closed(1)
    );
    require_images_idle(&program, &[&fixture.executable], deadline).unwrap();
    assert!(readback.elapsed() < Duration::from_secs(5));
    println!(
        "writer={host_pid} exited 0; successor observed Closed(1) and idle image in {:?}",
        readback.elapsed()
    );

    drop(home);
    drop(program);
    drop(data);
    drop(fixture);
    assert!(!root.exists(), "fixture directory survived cleanup");
    println!("removed {}", root.display());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InterruptedLaunch {
    BeforeResume,
    AfterResume,
    AfterListenersReady,
}

fn pending_refuses_successor_after_job_admission(case: &str, stage: InterruptedLaunch) {
    const HOST_ROOT: &str = "OCXD024_TEAM88_PENDING_JOB_HOST_ROOT";
    const IMAGE: &str = "ocxd024-team88-pending-job.exe";
    const INTERRUPTED: i32 = 73;

    if let Some(root) = std::env::var_os(HOST_ROOT) {
        let root = PathBuf::from(root);
        let data = PinnedDirectory::open_private(&root.join("desktop")).unwrap();
        let home = PinnedDirectory::open_private(&root.join("registered-home")).unwrap();
        let program = PinnedDirectory::open(&root).unwrap();
        let started = Instant::now();
        let deadline = started + Duration::from_secs(30);
        let mut writer = Registration::open(&data, &home, &program, deadline).unwrap();
        let launch = writer.begin(RegistrationState::Fresh, deadline).unwrap();
        assert_eq!(launch.generation(), 1);

        let image = root.join(IMAGE);
        let marker = root.join("runtime-entered");
        let mode = match stage {
            InterruptedLaunch::AfterListenersReady => "listen",
            _ => "child",
        };
        let mut runtime = Guarded(
            writer.create_suspended(
                launch,
                LaunchSpec {
                    executable: &image,
                    arguments: &[
                        mode.into(),
                        marker.as_os_str().into(),
                        root.join("runtime-release").into_os_string(),
                    ],
                    working_directory: &root,
                    user_profile: &root.join("profile 雪"),
                    opencodex_home: home.path(),
                    environment: &BTreeMap::from([(
                        "SystemRoot".into(),
                        std::env::var_os("SystemRoot").unwrap(),
                    )]),
                    stdout: &File::create_new(root.join("runtime.stdout")).unwrap(),
                    stderr: &File::create_new(root.join("runtime.stderr")).unwrap(),
                },
                deadline,
            )
            .unwrap(),
        );
        let pid = runtime.0.binding().process.pid;
        let member = runtime.0.verify_member_image(pid, &image).unwrap();
        assert!(!marker.exists(), "fixture ran before Job admission check");
        if stage != InterruptedLaunch::BeforeResume {
            runtime.0.resume().unwrap();
            wait_file(&marker);
            if stage == InterruptedLaunch::AfterListenersReady {
                let bound = runtime.0.listeners().unwrap();
                assert_eq!(bound.listeners.len(), 2);
                assert!(bound.listeners.iter().all(|(_, owner)| owner == &member));
                println!("original Job listeners ready: {:?}", bound.listeners);
            } else {
                assert_eq!(fs::read_to_string(marker).unwrap(), pid.to_string());
            }
        }
        fs::write(
            root.join("host-receipt"),
            format!("{pid}\n{}", member.creation_filetime),
        )
        .unwrap();
        println!(
            "host verified original Job member pid={pid}, stage={stage:?}, elapsed={:?}",
            started.elapsed()
        );
        // Skip Rust destructors while both the writer and original Job are held.
        std::process::exit(INTERRUPTED);
    }

    let profile = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
    let mut fixture = Fixture::new_in(&profile, IMAGE);
    fixture.preserve_on_failure = true;
    let root = fixture.root.clone();
    let data = create_private_directory(&root.join("desktop")).unwrap();
    let program = PinnedDirectory::open(&root).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let home =
        Registration::provision_home(&data, &root.join("registered-home"), &program, deadline)
            .unwrap();
    assert_eq!(
        Registration::observe(&data, &home, &program, deadline).unwrap(),
        RegistrationState::Fresh
    );

    let mut host = WaitingHost(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", case, "--nocapture"])
            .env(HOST_ROOT, &root)
            .spawn()
            .unwrap(),
    );
    let host_pid = host.0.id();
    let exit = host.0.wait().unwrap();
    assert_eq!(
        exit.code(),
        Some(INTERRUPTED),
        "host failed before retained runtime checkpoint"
    );
    let receipt = fs::read_to_string(root.join("host-receipt")).unwrap();
    let (pid, filetime) = receipt.split_once('\n').unwrap();
    let pid = pid.parse().unwrap();
    let filetime = filetime.parse().unwrap();
    let cleanup = SuspendedFixtureCleanup::retain(pid, filetime);
    let handle = cleanup.0.as_raw_handle();
    assert_eq!(
        unsafe { WaitForSingleObject(handle, 0) },
        WAIT_TIMEOUT,
        "admitted runtime did not survive host exit"
    );
    println!("host={host_pid} exit={INTERRUPTED}; retained runtime pid={pid} filetime={filetime}");
    if stage == InterruptedLaunch::AfterListenersReady {
        let rows = tcp_listeners().unwrap();
        let owned: Vec<_> = rows.iter().filter(|listener| listener.pid == pid).collect();
        assert_eq!(owned.len(), 2);
        for family in [ListenerFamily::Ipv4, ListenerFamily::Ipv6] {
            assert!(owned.iter().any(|listener| listener.family == family));
        }
        println!("original listeners survived host exit: {owned:?}");
    }

    let prove_refusal = |phase| {
        let started = Instant::now();
        let deadline = started + Duration::from_secs(5);
        let mut successor = Registration::open(&data, &home, &program, deadline).unwrap();
        let refusal = successor.begin(RegistrationState::Fresh, deadline).unwrap_err();
        assert_eq!(refusal.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(refusal.to_string(), "unresolved registration");
        drop(successor);
        assert_eq!(
            Registration::observe(&data, &home, &program, deadline).unwrap(),
            RegistrationState::Pending(1)
        );
        let elapsed = started.elapsed();
        assert!(elapsed < Duration::from_secs(5));
        println!("{phase}: {refusal} in {elapsed:?}");
    };
    prove_refusal("runtime alive");
    let expected_fixture_exit = if stage != InterruptedLaunch::BeforeResume {
        fs::write(root.join("runtime-release"), b"finish test fixture").unwrap();
        0
    } else {
        assert!(
            !root.join("runtime-entered").exists(),
            "fixture ran after its host exited before Resume"
        );
        cleanup
            .terminate()
            .expect("forced suspended fixture cleanup");
        242
    };
    assert_eq!(unsafe { WaitForSingleObject(handle, 3000) }, WAIT_OBJECT_0);
    let mut exit_code = u32::MAX;
    assert_ne!(unsafe { GetExitCodeProcess(handle, &mut exit_code) }, 0);
    assert_eq!(exit_code, expected_fixture_exit);
    prove_refusal("fixture exited");
    for record in ["ocx.pid", "runtime-port.json"] {
        assert!(!home.path().join(record).exists(), "unexpected {record}");
    }
    assert!(!tcp_listeners()
        .unwrap()
        .iter()
        .any(|listener| listener.pid == pid));

    drop(cleanup);
    drop(home);
    drop(program);
    drop(data);
    drop(fixture);
    assert!(!root.exists(), "fixture directory survived cleanup");
    println!(
        "fixture-only exit={exit_code}, no Closed recorded; removed {}",
        root.display()
    );
}

#[test]
fn home_environment_arguments_and_pre_resume_window() {
    let f = Fixture::new();
    let root = f.root.clone();
    let output = root.join("env.txt");
    let home = f.home.as_ref().unwrap().path();
    let client_home = client_home::client_home(home);
    assert!(!client_home.exists());
    let text = OsString::from("spaces \"quoted\" Unicode 雪 trailing\\");
    let mut r = f.launch(&["env".into(), output.as_os_str().into(), text.clone()]);
    std::thread::sleep(Duration::from_millis(30));
    assert!(
        !output.exists(),
        "no user code before Job assignment/resume"
    );
    PinnedDirectory::open_private(&client_home).unwrap();
    r.0.resume().unwrap();
    r.0.wait_normal_exit(Instant::now() + Duration::from_secs(5))
        .unwrap();
    let value = fs::read_to_string(&output).unwrap();
    assert_eq!(
        value,
        format!(
            "{}\n{}\n{}\n{}\n{}",
            f.root.join("profile 雪").display(),
            f.root.join("profile 雪").display(),
            home.display(),
            client_home.display(),
            text.to_string_lossy()
        )
    );
    drop(r);
    drop(f);
}
#[test]
fn root_exit_is_not_complete_while_owned_child_remains() {
    let f = Fixture::new();
    let root = f.root.clone();
    let child_ready = root.join("child-pid");
    let child_release = root.join("child-release");
    let root_release = root.join("root-release");
    let mut r = f.launch(&[
        "family".into(),
        child_ready.as_os_str().into(),
        child_release.as_os_str().into(),
        root_release.as_os_str().into(),
    ]);
    r.0.resume().unwrap();
    wait_file(&child_ready);
    let pid = fs::read_to_string(&child_ready)
        .unwrap()
        .parse::<u32>()
        .unwrap();
    let before = r.0.family_state().unwrap();
    println!("controlled original family: {before:?}");
    assert!(before.active_members.iter().any(|p| p.pid == pid));
    fs::write(&root_release, b"root exits normally").unwrap();
    assert!(r
        .0
        .wait_normal_exit(Instant::now() + Duration::from_millis(80))
        .is_err());
    assert_eq!(r.0.root_state().unwrap(), ProcessState::Exited { code: 0 });
    assert!(r
        .0
        .family_state()
        .unwrap()
        .active_members
        .iter()
        .any(|p| p.pid == pid));
    fs::write(&child_release, b"child normal exit").unwrap();
    assert!(r
        .0
        .wait_normal_exit(Instant::now() + Duration::from_secs(5))
        .unwrap()
        .complete_exit());
    drop(r);
    drop(f);
}
#[test]
fn restart_exit_requires_complete_original_job_and_clear_listeners() {
    let profile = std::env::var_os("USERPROFILE").unwrap();
    let mut fixture = Fixture::new_in(Path::new(&profile), "fixture.exe");
    fixture.preserve_on_failure = true;
    let data = create_private_directory(&fixture.root.join("desktop")).unwrap();
    let program = PinnedDirectory::open(&fixture.root).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    fixture.home = Some(
        Registration::provision_home(
            &data,
            &fixture.root.join("registered-home"),
            &program,
            deadline,
        )
        .unwrap(),
    );
    let home = fixture.home.as_ref().unwrap();
    let mut registration = Registration::open(&data, home, &program, deadline).unwrap();
    let launch = registration.begin(RegistrationState::Fresh, deadline).unwrap();
    let generation = launch.generation();
    let unrelated_ready = fixture.root.join("unrelated-ports");
    let unrelated_child_release = fixture.root.join("unrelated-child-release");
    let unrelated_root_release = fixture.root.join("unrelated-root-release");
    let mut unrelated = fixture.launch(&[
        "restart-family".into(),
        unrelated_ready.as_os_str().into(),
        unrelated_child_release.as_os_str().into(),
        unrelated_root_release.as_os_str().into(),
    ]);
    unrelated.0.resume().unwrap();
    wait_file(&unrelated_ready);
    let unrelated_listeners = unrelated.0.listeners().unwrap();
    let unrelated_port = unrelated_listeners
        .listeners
        .iter()
        .find(|(listener, _)| listener.family == ListenerFamily::Ipv4)
        .unwrap()
        .0
        .port;
    fs::write(&unrelated_child_release, b"normal child exit").unwrap();
    fs::write(&unrelated_root_release, b"unrelated restart exit").unwrap();
    assert!(unrelated
        .0
        .wait_normal_exit(deadline)
        .unwrap()
        .complete_exit_with_code(75));
    assert_eq!(
        registration
            .begin_replacement(
                generation,
                &mut unrelated.0,
                &unrelated_listeners,
                unrelated_port,
                deadline,
            )
            .unwrap_err()
            .to_string(),
        "runtime does not own this registration generation",
        "exit 75 from a different Job in the same HOME must not advance Pending({generation})"
    );
    println!("same HOME, unrelated completed Job exit 75 refused at Pending({generation})");
    drop(unrelated);
    let ready = fixture.root.join("ports");
    let child_release = fixture.root.join("child-release");
    let root_release = fixture.root.join("root-release");
    let mut runtime = fixture.launch_with(
        &[
            "restart-family".into(),
            ready.as_os_str().into(),
            child_release.as_os_str().into(),
            root_release.as_os_str().into(),
        ],
        |spec| registration.create_suspended(launch, spec, deadline),
    );
    runtime.0.resume().unwrap();
    wait_file(&ready);
    let original = runtime.0.listeners().unwrap();
    assert_eq!(original.listeners.len(), 2);
    let service = &original
        .listeners
        .iter()
        .find(|(listener, _)| listener.family == ListenerFamily::Ipv4)
        .unwrap()
        .0;
    fs::write(&root_release, b"request restart").unwrap();
    let root_deadline = Instant::now() + Duration::from_secs(3);
    while runtime.0.root_state().unwrap() == ProcessState::Running {
        assert!(
            Instant::now() < root_deadline,
            "restart fixture root did not exit"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        registration
            .begin_replacement(
                generation,
                &mut runtime.0,
                &original,
                service.port,
                Instant::now() + Duration::from_millis(100)
            )
            .unwrap_err()
            .kind(),
        io::ErrorKind::TimedOut
    );
    let active = runtime.0.family_state().unwrap();
    println!("restart request with active member: {active:?}");
    assert_eq!(active.root, ProcessState::Exited { code: 75 });
    assert!(!active.complete_exit_with_code(75));
    assert!(!listener_exit_readback(&original, service.port)
        .unwrap()
        .is_empty());

    fs::write(&child_release, b"normal child exit").unwrap();
    let exited = runtime
        .0
        .wait_normal_exit(Instant::now() + Duration::from_secs(5))
        .unwrap();
    println!("original restart family fully exited: {exited:?}");
    assert!(exited.complete_exit_with_code(75));
    assert!(!exited.complete_exit_with_code(0));
    let deadline = Instant::now() + Duration::from_secs(5);
    assert_eq!(
        runtime
            .0
            .verify_exit_readback(&original, service.port, 0, deadline)
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidData,
    );
    let replacement =
        std::net::TcpListener::bind((std::net::Ipv6Addr::LOCALHOST, service.port)).unwrap();
    let remaining = listener_exit_readback(&original, service.port).unwrap();
    println!(
        "service port {} with replacement: {remaining:?}",
        service.port
    );
    assert!(remaining.iter().any(|listener| {
        listener.family == ListenerFamily::Ipv6 && listener.pid == std::process::id()
    }));
    assert_eq!(
        registration
            .begin_replacement(
                generation,
                &mut runtime.0,
                &original,
                service.port,
                deadline
            )
            .unwrap_err()
            .kind(),
        io::ErrorKind::AddrInUse,
    );
    drop(replacement);
    assert_eq!(
        registration
            .begin_replacement(
                generation,
                &mut runtime.0,
                &original,
                service.port,
                Instant::now()
            )
            .unwrap_err()
            .kind(),
        io::ErrorKind::TimedOut,
    );
    assert_eq!(
        registration
            .begin_replacement(
                generation + 1,
                &mut runtime.0,
                &original,
                service.port,
                deadline
            )
            .unwrap_err()
            .to_string(),
        "registration generation does not match"
    );
    for name in ["ocx.pid", "runtime-port.json"] {
        let record = home.path().join(name);
        fs::write(&record, b"still present").unwrap();
        assert_eq!(
            registration
                .begin_replacement(
                    generation,
                    &mut runtime.0,
                    &original,
                    service.port,
                    deadline
                )
                .unwrap_err()
                .to_string(),
            "official runtime record still present"
        );
        fs::remove_file(record).unwrap();
        println!("restart request refused with {name} present");
    }
    assert_eq!(
        registration
            .record_normal_exit(
                generation,
                &mut runtime.0,
                &original,
                service.port,
                deadline
            )
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidData
    );
    let replacement = registration
        .begin_replacement(generation, &mut runtime.0, &original, service.port, deadline)
        .unwrap();
    let next = replacement.generation();
    assert_eq!(next, generation + 1);
    for (attempt, error) in [
        (generation, "registration generation does not match"),
        (next, "runtime does not own this registration generation"),
    ] {
        assert_eq!(
            registration
                .begin_replacement(attempt, &mut runtime.0, &original, service.port, deadline)
                .unwrap_err()
                .to_string(),
            error
        );
    }
    drop(registration);
    assert_eq!(
        Registration::observe(&data, home, &program, deadline).unwrap(),
        RegistrationState::Pending(next)
    );
    assert!(Registration::open(&data, home, &program, deadline)
        .unwrap()
        .begin(RegistrationState::Fresh, deadline)
        .is_err());
    println!("exit 75 reserved Pending({next}) once; successor Start refused after reopen");
    let started = Instant::now();
    let deadline = started + Duration::from_secs(30);
    let mut registration = Registration::open(&data, home, &program, deadline).unwrap();
    let replacement_ready = fixture.root.join("replacement-ports");
    let replacement_release = fixture.root.join("replacement-release");
    let mut successor = fixture.launch_with(
        &[
            "listen".into(),
            replacement_ready.as_os_str().into(),
            replacement_release.as_os_str().into(),
        ],
        |spec| registration.create_suspended(replacement, spec, deadline),
    );
    successor.0.resume().unwrap();
    wait_file(&replacement_ready);
    let replacement_listeners = successor.0.listeners().unwrap();
    let replacement_port = replacement_listeners
        .listeners
        .iter()
        .find(|(listener, _)| listener.family == ListenerFamily::Ipv4)
        .unwrap()
        .0
        .port;
    assert!(started.elapsed() < Duration::from_secs(30));
    let deadline = Instant::now() + Duration::from_secs(10);
    fs::write(&replacement_release, b"normal replacement exit").unwrap();
    assert!(registration
        .record_normal_exit(
            next,
            &mut successor.0,
            &replacement_listeners,
            replacement_port,
            deadline,
        )
        .unwrap()
        .complete_exit_with_code(0));
    drop(registration);
    assert_eq!(
        Registration::observe(&data, home, &program, deadline).unwrap(),
        RegistrationState::Closed(next)
    );
    println!("replacement Job verified normal exit 0 and Closed({next})");
    let root = fixture.root.clone();
    drop(successor);
    drop(runtime);
    drop(program);
    drop(data);
    drop(fixture);
    assert!(!root.exists(), "fixture directory survived cleanup");
    println!("removed {}", root.display());
}

#[test]
fn real_ipv4_ipv6_listeners_bind_to_original_job_generation() {
    let f = Fixture::new();
    let root = f.root.clone();
    let ready = root.join("ports");
    let release = root.join("release");
    let mut r = f.launch(&[
        "listen".into(),
        ready.as_os_str().into(),
        release.as_os_str().into(),
    ]);
    r.0.resume().unwrap();
    wait_file(&ready);
    let ports: Vec<u16> = fs::read_to_string(&ready)
        .unwrap()
        .lines()
        .map(|s| s.parse().unwrap())
        .collect();
    let observed = r.0.listeners().unwrap();
    println!("native IPv4/IPv6 observations: {observed:?}");
    assert_eq!(observed.listeners.len(), 2);
    for (l, p) in &observed.listeners {
        assert!(ports.contains(&l.port));
        assert_eq!(p, &r.0.binding().process);
    }
    assert!(observed
        .listeners
        .iter()
        .any(|(l, _)| l.family == ListenerFamily::Ipv4));
    assert!(observed
        .listeners
        .iter()
        .any(|(l, _)| l.family == ListenerFamily::Ipv6));
    fs::write(&release, b"normal exit").unwrap();
    r.0.wait_normal_exit(Instant::now() + Duration::from_secs(5))
        .unwrap();
    assert!(listener_exit_readback(&observed, ports[0])
        .unwrap()
        .is_empty());
    drop(r);
    drop(f);
}

#[test]
fn timeout_is_observation_only_and_force_is_separately_typed() {
    let f = Fixture::new();
    let ready = f.root.join("live");
    let release = f.root.join("release");
    let mut r = f.launch(&[
        "child".into(),
        ready.as_os_str().into(),
        release.as_os_str().into(),
    ]);
    r.0.resume().unwrap();
    wait_file(&ready);
    assert!(r
        .0
        .wait_normal_exit(Instant::now() + Duration::from_millis(30))
        .is_err());
    assert_eq!(r.0.root_state().unwrap(), ProcessState::Running);
    let cleanup =
        r.0.force_owned_cleanup(Instant::now() + Duration::from_secs(3))
            .unwrap();
    assert!(cleanup.forced);
    assert!(cleanup.final_state.complete_exit());
    assert_eq!(cleanup.final_state.root, ProcessState::Exited { code: 242 });
    println!("separate forced-cleanup fact, not normal stop: {cleanup:?}");
}

#[test]
fn replacement_on_service_port_prevents_exit_readback_across_addresses_and_families() {
    let f = Fixture::new();
    let root = f.root.clone();
    let ready = root.join("ports");
    let release = root.join("release");
    let mut r = f.launch(&[
        "listen".into(),
        ready.as_os_str().into(),
        release.as_os_str().into(),
    ]);
    r.0.resume().unwrap();
    wait_file(&ready);
    let seen = r.0.listeners().unwrap();
    fs::write(&release, b"normal").unwrap();
    r.0.wait_normal_exit(Instant::now() + Duration::from_secs(5))
        .unwrap();
    let original = &seen
        .listeners
        .iter()
        .find(|(l, _)| l.family == ListenerFamily::Ipv4)
        .unwrap()
        .0;
    for address in [
        original.address,
        std::net::Ipv4Addr::UNSPECIFIED.into(),
        std::net::Ipv6Addr::LOCALHOST.into(),
    ] {
        let replacement = std::net::TcpListener::bind((address, original.port)).unwrap();
        let remaining = listener_exit_readback(&seen, original.port).unwrap();
        assert!(
            remaining.iter().any(|l| {
                l.pid == std::process::id() && l.port == original.port && l.address == address
            }),
            "exit readback missed a replacement listener at {address}:{}",
            original.port,
        );
        drop(replacement);
    }
    let other = &seen
        .listeners
        .iter()
        .find(|(l, _)| l.family == ListenerFamily::Ipv6)
        .unwrap()
        .0;
    let replacement = std::net::TcpListener::bind((other.address, other.port)).unwrap();
    assert!(listener_exit_readback(&seen, original.port)
        .unwrap()
        .iter()
        .any(|l| l.pid == std::process::id()
            && l.address == other.address
            && l.port == other.port));
    drop(replacement);
    assert!(listener_exit_readback(&seen, original.port)
        .unwrap()
        .is_empty());
}

#[test]
fn team88_registration_rolls_back_after_create_process_rejects_bad_image() {
    let profile = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
    let mut fixture = Fixture::new_in(&profile, "ocxd024-rollback-fixture.exe");
    fixture.preserve_on_failure = true;
    let data = create_private_directory(&fixture.root.join("desktop")).unwrap();
    let program = PinnedDirectory::open(&fixture.root).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let home = Registration::provision_home(
        &data,
        &fixture.root.join("registered-home"),
        &program,
        deadline,
    )
    .unwrap();
    let mut registration = Registration::open(&data, &home, &program, deadline).unwrap();
    let launch = registration
        .begin(RegistrationState::Fresh, deadline)
        .unwrap();
    let invalid = fixture.root.join("invalid.exe");
    fs::write(&invalid, b"not a Windows executable").unwrap();
    let result = registration.create_suspended(
        launch,
        LaunchSpec {
            executable: &invalid,
            arguments: &[],
            working_directory: &fixture.root,
            user_profile: &profile,
            opencodex_home: home.path(),
            environment: &BTreeMap::from([(
                "SystemRoot".into(),
                std::env::var_os("SystemRoot").unwrap(),
            )]),
            stdout: fixture.out.as_ref().unwrap(),
            stderr: fixture.err.as_ref().unwrap(),
        },
        deadline,
    );
    let rollback = match result {
        Err(RegisteredCreationError::NotCreated { error, rollback }) => {
            let raw = error.raw_os_error();
            assert!(
                matches!(raw, Some(193 | 216)),
                "expected ERROR_BAD_EXE_FORMAT or ERROR_EXE_MACHINE_TYPE_MISMATCH, got {raw:?}"
            );
            println!("CreateProcessW returned Win32 {raw:?}, with no creation");
            rollback
        }
        Err(other) => panic!("unexpected registration creation error: {other:?}"),
        Ok(runtime) => {
            let _owned = Guarded(runtime);
            panic!("invalid image unexpectedly created a process");
        }
    };
    registration
        .record_no_creation_rollback(rollback, deadline, || Ok(()))
        .unwrap();
    drop(registration);
    assert_eq!(
        Registration::observe(&data, &home, &program, deadline).unwrap(),
        RegistrationState::RolledBack(1)
    );
    assert_eq!(fixture.out.as_ref().unwrap().metadata().unwrap().len(), 0);
    drop(home);
    drop(program);
    drop(data);
    let root = fixture.root.clone();
    drop(fixture);
    assert!(!root.try_exists().unwrap());
    println!("RolledBack(1) observed; removed {}", root.display());
}

#[test]
fn case_duplicate_environment_is_rejected_without_running_child() {
    let f = Fixture::new();
    let marker = f.root.join("should-not-run");
    let args = ["env".into(), marker.as_os_str().into(), "x".into()];
    let mut env = BTreeMap::new();
    env.insert("PATH".into(), "a".into());
    env.insert("Path".into(), "b".into());
    let profile = f.root.join("profile 雪");
    let spec = || LaunchSpec {
        executable: &f.executable,
        arguments: &args,
        working_directory: &f.root,
        user_profile: &profile,
        opencodex_home: f.home.as_ref().unwrap().path(),
        environment: &env,
        stdout: f.out.as_ref().unwrap(),
        stderr: f.err.as_ref().unwrap(),
    };
    assert!(matches!(
        OwnedRuntime::create_suspended(spec(), Instant::now()),
        Err(CreateSuspendedError::NotCreated(error)) if error.kind() == io::ErrorKind::TimedOut
    ));
    let result = OwnedRuntime::create_suspended(spec(), Instant::now() + Duration::from_secs(30));
    assert!(matches!(result, Err(CreateSuspendedError::NotCreated(_))));
    assert!(!marker.exists());
}
