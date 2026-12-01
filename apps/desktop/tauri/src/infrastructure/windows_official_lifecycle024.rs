//! Process-local production authority for unchanged official2.99. No adoption,
//! durable recovery journal or manager-restart handle transfer is invented here.
use super::windows_official_runtime024::{
    self as native, LaunchSpec, OwnedListeners, OwnedRuntime, PendingLaunch, ProcessState,
    RegisteredCreationError, Registration, RegistrationState,
};
use crate::{
    errors::{AppError, AppResult},
    infrastructure::{locking, platform, runtime_executable::SharedRuntimeExecutable},
    modules::{
        data_root,
        process::{LifecycleAction, LifecycleResult, ProcessCommand},
        runtime::{official_lifecycle024 as shared, port, program_image, program_selection},
        status::CollectError,
    },
};
use std::{
    fs::{self, File, OpenOptions},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

fn fail(code: &str, detail: &str) -> AppError {
    AppError::RuntimeManaged {
        code: code.into(),
        detail: detail.into(),
    }
}
fn unknown<T>(_: T) -> AppError {
    fail(
        "windows024_owner_unknown",
        "原生句柄、Job、来源或原记录未确认；保留原owner，未推断成功",
    )
}
fn registration_error(error: std::io::Error) -> AppError {
    if error.kind() == std::io::ErrorKind::TimedOut {
        AppError::Timeout
    } else {
        fail("windows024_registration_unknown", &error.to_string())
    }
}
fn budget(deadline: Instant) -> AppResult<()> {
    if Instant::now() >= deadline {
        Err(AppError::Timeout)
    } else {
        Ok(())
    }
}
fn same(a: &Path, b: &Path) -> bool {
    dunce::simplified(a)
        .to_string_lossy()
        .replace('/', &char::from(92).to_string())
        .eq_ignore_ascii_case(
            &dunce::simplified(b)
                .to_string_lossy()
                .replace('/', &char::from(92).to_string()),
        )
}
fn system_console() -> AppResult<PathBuf> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
    }
    let mut buffer = vec![0u16; 32768];
    let n = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) };
    if n == 0 || n as usize >= buffer.len() {
        return Err(unknown(()));
    }
    Ok(
        PathBuf::from(String::from_utf16(&buffer[..n as usize]).map_err(unknown)?)
            .join("conhost.exe"),
    )
}

// Shared by GUI, IPC runner and status. A short registry lock never spans I/O.
// Owners deliberately remain retained even after a failed action or runner Drop.
static OWNERS: OnceLock<Mutex<Vec<Arc<Slot>>>> = OnceLock::new();
struct Slot {
    runtime: SharedRuntimeExecutable,
    root: PathBuf,
    home: PathBuf,
    profile: PathBuf,
    owner: Mutex<Option<Owner>>,
    cancel: AtomicBool,
}
struct Owner {
    runtime: SharedRuntimeExecutable,
    selected: program_selection::SelectedProgram,
    root: PathBuf,
    profile: PathBuf,
    home: PathBuf,
    data_pin: native::PinnedDirectory,
    home_pin: native::PinnedDirectory,
    program_pin: native::PinnedDirectory,
    generation: u64,
    launch: ProcessCommand,
    settings_revision: String,
    native: OwnedRuntime,
    service: Option<(u32, u16, String)>,
    original_listeners: Option<OwnedListeners>,
    restart_eligible: bool,
    stopped: bool,
    stage: &'static str,
    _outputs: [File; 2],
    _pins: Vec<File>,
}
enum SlotLookup {
    Matching(Arc<Slot>),
    NoMatchingSlot,
    ConflictingRoot,
}

fn lookup_slot(
    registry: &[Arc<Slot>],
    runtime: &SharedRuntimeExecutable,
    root: &Path,
    home: &Path,
) -> SlotLookup {
    if let Some(slot) = registry
        .iter()
        .find(|s| Arc::ptr_eq(&s.runtime, runtime) && same(&s.home, home))
    {
        return SlotLookup::Matching(slot.clone());
    }
    // A refreshed provider/H must not strand a previous process-local owner.
    if registry.iter().any(|s| same(&s.root, root)) {
        SlotLookup::ConflictingRoot
    } else {
        SlotLookup::NoMatchingSlot
    }
}

fn slot(runtime: &SharedRuntimeExecutable, home: &Path, create: bool) -> AppResult<Arc<Slot>> {
    let root = runtime
        .managed_installation_root()
        .ok_or_else(|| unknown(()))?;
    let profile = create.then(platform::home_dir).flatten();
    let mut registry = OWNERS
        .get_or_init(Default::default)
        .lock()
        .map_err(unknown)?;
    match lookup_slot(&registry, runtime, &root, home) {
        SlotLookup::Matching(slot) => return Ok(slot),
        SlotLookup::NoMatchingSlot if create => {}
        SlotLookup::NoMatchingSlot | SlotLookup::ConflictingRoot => return Err(unknown(())),
    }
    let slot = Arc::new(Slot {
        runtime: runtime.clone(),
        root,
        home: home.into(),
        profile: profile.ok_or_else(|| unknown(()))?,
        owner: Mutex::new(None),
        cancel: AtomicBool::new(false),
    });
    registry.push(slot.clone());
    Ok(slot)
}
impl Owner {
    /// Installed source and selected image only. Safe after the original
    /// process has exited; it does not query a terminated process handle.
    fn source_identity(&self, deadline: Instant) -> AppResult<()> {
        budget(deadline)?;
        if self.runtime.managed_installation_root().as_ref() != Some(&self.root)
            || self.runtime.executable().as_ref() != Some(&self.selected.stable_entry)
        {
            return Err(unknown(()));
        }
        program_selection::verify_current(&self.root, &self.selected)?;
        budget(deadline)
    }
    fn source(&self, deadline: Instant) -> AppResult<()> {
        self.source_identity(deadline)?;
        self.native
            .verify_binding(self.native.binding())
            .map_err(unknown)?;
        budget(deadline)
    }
    fn live(
        &mut self,
        pid: u32,
        port: u16,
        digest: &str,
        deadline: Instant,
    ) -> AppResult<OwnedListeners> {
        self.stage = "native-source";
        self.source(deadline)?;
        if self.stopped || port == 0 || digest.len() != 64 {
            return Err(unknown(()));
        }
        if self
            .service
            .as_ref()
            .is_some_and(|s| s != &(pid, port, digest.into()))
        {
            return Err(unknown(()));
        }
        self.stage = "service-image";
        let bundled_bun = self
            .selected
            .paths
            .package_root
            .join("node_modules/bun/bin/bun.exe");
        if self.native.verify_member_image(pid, &bundled_bun).is_err() {
            self.native
                .verify_member_image(pid, &self.selected.paths.bun)
                .map_err(unknown)?;
        }
        self.stage = "native-listeners";
        let listeners = self.native.listeners().map_err(unknown)?;
        if !listeners
            .listeners
            .iter()
            .any(|(l, _)| l.pid == pid && l.port == port && l.address.is_loopback())
            || listeners
                .listeners
                .iter()
                .any(|(l, _)| !l.address.is_loopback())
        {
            return Err(unknown(()));
        }
        for member in &listeners.family.active_members {
            self.stage = "job-member-image";
            let console = system_console()?;
            let image = if same(&member.executable, &self.selected.paths.node) {
                &self.selected.paths.node
            } else if same(&member.executable, &self.selected.paths.bun) {
                &self.selected.paths.bun
            } else if same(&member.executable, &bundled_bun) {
                &bundled_bun
            } else if same(&member.executable, &console) {
                &console
            } else {
                return Err(unknown(()));
            };
            self.native
                .verify_member_image(member.pid, image)
                .map_err(unknown)?;
        }
        self.source(deadline)?;
        Ok(listeners)
    }
    async fn observe(&mut self, deadline: Instant) -> Result<serde_json::Value, CollectError> {
        self.stage = "observation-source";
        self.source(deadline).map_err(status_error)?;
        self.stage = "typed-health-ready";
        let observed =
            shared::observe_official024(self.runtime.clone(), self.home.clone(), deadline).await?;
        if !observed.ready() {
            return Err(CollectError::Unreachable);
        }
        let listeners = self
            .live(
                observed.pid(),
                observed.port(),
                observed.record_sha256(),
                deadline,
            )
            .map_err(status_error)?;
        observed.check_current(&self.runtime, &self.home)?;
        budget(deadline).map_err(status_error)?;
        self.service = Some((
            observed.pid(),
            observed.port(),
            observed.record_sha256().into(),
        ));
        self.original_listeners = Some(listeners);
        self.stage = "ready-current";
        Ok(
            serde_json::json!({"status":"running","ready":true,"pid":observed.pid(),"port":observed.port(),"version":observed.version(),"protection":"retained-job","rebootSafe":false}),
        )
    }
    async fn stop(&mut self, deadline: Instant) -> AppResult<()> {
        self.source(deadline)?;
        if self.stopped {
            // A repeat Stop has no live service. It is not a new stop proof.
            return Err(fail(
                "windows024_already_stopped",
                "本次原生拥有者已确认正常退出，重复停止不重新宣告",
            ));
        }
        let data = self.data_pin.path().to_owned();
        let home = self.home.clone();
        let _settings = port::PortSettingsGuard::lock_for_start(&data, &home, deadline)?;
        check_home_binding(&data, &home)?;
        if self.registration_state(deadline)? != RegistrationState::Pending(self.generation) {
            return Err(unknown(()));
        }
        self.observe(deadline).await.map_err(unknown)?;
        let image_verification = program_image::verify_until(&self.selected, deadline);
        budget(deadline)?;
        image_verification?;
        self.source(deadline)?;
        let runtime = self.runtime.clone();
        let home = self.home.clone();
        let pid = self.service.as_ref().ok_or_else(|| unknown(()))?.0;
        let mut listeners = None;
        let accepted = shared::request_stop_official024(
            runtime,
            home,
            pid,
            deadline,
            &mut LiveBoundary {
                owner: self,
                deadline,
                listeners: &mut listeners,
            },
            |_| {},
        )
        .await
        .map_err(unknown)?;
        if self.service.as_ref()
            != Some(&(
                accepted.pid(),
                accepted.port(),
                accepted.record_sha256().into(),
            ))
        {
            return Err(unknown(()));
        }
        let listeners = listeners.ok_or_else(|| unknown(()))?;
        self.original_listeners = Some(listeners);
        self.stage = "native-normal-exit";
        // The official root's exit code is the service outcome. Console hosts
        // and Codex child sessions may exit nonzero while the proxy shuts
        // down; every member still has to be exited, with none active.
        self.source_identity(deadline)?;
        check_home_binding(&data, &self.home)?;
        let mut registration =
            Registration::open(&self.data_pin, &self.home_pin, &self.program_pin, deadline)
                .map_err(registration_error)?;
        registration
            .record_normal_exit(
                self.generation,
                &mut self.native,
                self.original_listeners
                    .as_ref()
                    .ok_or_else(|| unknown(()))?,
                accepted.port(),
                deadline,
            )
            .map_err(registration_error)?;
        drop(registration);
        if self.registration_state(deadline)? != RegistrationState::Closed(self.generation) {
            return Err(unknown(()));
        }
        budget(deadline)?;
        self.stopped = true;
        Ok(())
    }

    fn registration_state(&self, deadline: Instant) -> AppResult<RegistrationState> {
        Registration::observe(&self.data_pin, &self.home_pin, &self.program_pin, deadline)
            .map_err(registration_error)
    }
}
fn runtime_records_absent(home: &Path) -> AppResult<()> {
    native::runtime_records_absent(home).map_err(unknown)
}

fn launch_outputs(data: &Path) -> AppResult<[File; 2]> {
    let dir = data
        .join("logs")
        .join(format!("windows024-{}", uuid::Uuid::new_v4()));
    platform::create_private_dir_all(&dir, 0o700).map_err(unknown)?;
    Ok([
        platform::create_new_private_file(&dir.join("stdout.private.log"), 0o600)
            .map_err(unknown)?,
        platform::create_new_private_file(&dir.join("stderr.private.log"), 0o600)
            .map_err(unknown)?,
    ])
}

fn create_supervised(
    registration: &mut Registration,
    pending: PendingLaunch,
    plan: &shared::LaunchPlan,
    outputs: &[File; 2],
) -> Result<OwnedRuntime, RegisteredCreationError> {
    let mut environment = plan.environment().clone();
    environment.insert("OCX_DESKTOP_SUPERVISED".into(), "1".into());
    registration.create_suspended(
        pending,
        LaunchSpec {
            executable: plan.executable(),
            arguments: plan.arguments(),
            working_directory: plan.user_profile(),
            user_profile: plan.user_profile(),
            opencodex_home: plan.opencodex_home(),
            environment: &environment,
            stdout: &outputs[0],
            stderr: &outputs[1],
        },
        plan.deadline(),
    )
}

fn creation_error(error: RegisteredCreationError) -> AppError {
    match error {
        RegisteredCreationError::InvalidPending(error) => registration_error(error),
        RegisteredCreationError::NotCreated { error, .. } => fail(
            "windows024_not_created",
            &format!("挂起进程未创建，保留未决登记：{error}"),
        ),
        RegisteredCreationError::CreatedButUnverified {
            pid,
            admission,
            cleanup,
        } => fail(
            "windows024_created_unverified",
            &format!("已创建挂起进程 pid={pid}，接管未确认：{admission}；强制清理：{cleanup:?}"),
        ),
    }
}

async fn resume_until_ready(
    owner: &mut Owner,
    cancel: &AtomicBool,
    deadline: Instant,
) -> AppResult<()> {
    if cancel.load(Ordering::SeqCst) {
        return Err(unknown(()));
    }
    budget(deadline)?;
    owner.native.resume().map_err(unknown)?;
    loop {
        if Instant::now() >= deadline {
            return Err(fail(
                "lifecycle_timeout",
                &format!("原30秒内未确认就绪；stage={}；owner保留", owner.stage),
            ));
        }
        if cancel.load(Ordering::SeqCst) {
            return Err(fail(
                "windows024_cancelled_retained",
                "取消后保留原owner，未强杀服务",
            ));
        }
        if let ProcessState::Exited { code } = owner.native.root_state().map_err(unknown)? {
            if code == 75 {
                return Err(fail(
                    "windows024_restart_requested_retained",
                    "官方launcher在就绪前请求监督重启 exit_code=75；原owner保留",
                ));
            }
            if code != 0 {
                return Err(fail(
                    "windows024_start_exit",
                    &format!("官方launcher非零退出 exit_code={code}；原owner保留"),
                ));
            }
        }
        if owner.observe(deadline).await.is_ok() {
            // The official server delegates restart to the direct launcher.
            // Ordinary readiness remains available without that lineage proof.
            let parent = owner.native.binding().process.clone();
            let pid = owner.service.as_ref().ok_or_else(|| unknown(()))?.0;
            owner.restart_eligible = owner
                .native
                .captured_command(pid)
                .is_ok_and(|command| command.parent == parent);
            budget(deadline)?;
            if cancel.load(Ordering::SeqCst) {
                return Err(unknown(()));
            }
            return Ok(());
        }
        tokio::time::sleep(
            Duration::from_millis(20).min(deadline.saturating_duration_since(Instant::now())),
        )
        .await;
    }
}

async fn replace_exited_owner(
    owner: &mut Owner,
    cancel: &AtomicBool,
    deadline: Instant,
) -> AppResult<()> {
    let data = owner.data_pin.path().to_owned();
    let home = owner.home.clone();
    let settings = port::PortSettingsGuard::lock_for_start(&data, &home, deadline)?;
    let (_, service_port, _) = owner.service.as_ref().ok_or_else(|| unknown(()))?;
    let service_port = *service_port;
    let original = owner
        .original_listeners
        .as_ref()
        .ok_or_else(|| unknown(()))?;
    let mut launch = owner.launch.clone();
    launch.requested_port = Some(service_port);
    let recheck = |owner: &Owner| -> AppResult<()> {
        owner.source_identity(deadline)?;
        check_home_binding(&data, &home)?;
        if settings.read()?.revision != owner.settings_revision || cancel.load(Ordering::SeqCst) {
            return Err(unknown(()));
        }
        budget(deadline)
    };
    recheck(owner)?;
    let plan = shared::LaunchPlan::prepare(&owner.runtime, &launch, deadline)?;
    if plan.program_root() != owner.root.as_path() {
        return Err(unknown(()));
    }
    plan.verify_full(&owner.runtime)?;
    let mut registration = Registration::open(
        &owner.data_pin,
        &owner.home_pin,
        &owner.program_pin,
        deadline,
    )
    .map_err(registration_error)?;
    let pending = registration
        .begin_replacement(
            owner.generation,
            &mut owner.native,
            original,
            service_port,
            deadline,
        )
        .map_err(registration_error)?;
    let outputs = launch_outputs(&data)?;
    plan.check_current(&owner.runtime)?;
    recheck(owner)?;
    runtime_records_absent(&home)?;
    if !native::listener_exit_readback(original, service_port)
        .map_err(unknown)?
        .is_empty()
    {
        return Err(unknown(()));
    }
    budget(deadline)?;
    let generation = pending.generation();
    let native =
        create_supervised(&mut registration, pending, &plan, &outputs).map_err(creation_error)?;
    drop(registration);
    owner.native = native;
    owner.generation = generation;
    owner.service = None;
    let original = owner.original_listeners.take().ok_or_else(|| unknown(()))?;
    owner.restart_eligible = false;
    owner.stage = "replacement-created-suspended";
    owner._outputs = outputs;
    plan.check_current(&owner.runtime)?;
    recheck(owner)?;
    runtime_records_absent(&home)?;
    if owner.registration_state(deadline)? != RegistrationState::Pending(generation)
        || !native::listener_exit_readback(&original, service_port)
            .map_err(unknown)?
            .is_empty()
    {
        return Err(unknown(()));
    }
    resume_until_ready(owner, cancel, deadline).await
}

fn supervise_restarts(entry: Arc<Slot>, mut generation: u64) {
    loop {
        std::thread::sleep(Duration::from_millis(100));
        let mut guard = match entry.owner.try_lock() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::WouldBlock) => continue,
            Err(std::sync::TryLockError::Poisoned(_)) => return,
        };
        let Some(owner) = guard.as_mut() else { return };
        if owner.generation != generation || owner.stopped || entry.cancel.load(Ordering::SeqCst) {
            return;
        }
        match owner.native.root_state() {
            Ok(ProcessState::Running) => continue,
            Ok(ProcessState::Exited { code: 75 }) if owner.restart_eligible => {}
            _ => return,
        }
        let started = Instant::now();
        let deadline = started + crate::modules::process::runner_start_timeout();
        if let Err(error) =
            tauri::async_runtime::block_on(replace_exited_owner(owner, &entry.cancel, deadline))
        {
            eprintln!("windows024 supervised restart refused: {error}");
            return;
        }
        generation = owner.generation;
    }
}
struct LiveBoundary<'a> {
    owner: &'a mut Owner,
    deadline: Instant,
    listeners: &'a mut Option<OwnedListeners>,
}
impl shared::RetainedService for LiveBoundary<'_> {
    fn verify_live(&mut self, pid: u32, port: u16, digest: &str) -> Result<(), CollectError> {
        let listeners = self
            .owner
            .live(pid, port, digest, self.deadline)
            .map_err(|_| CollectError::Unreachable)?;
        *self.listeners = Some(listeners);
        Ok(())
    }
}

pub(crate) fn execute(
    runtime: &SharedRuntimeExecutable,
    command: &ProcessCommand,
    data: &Path,
    window: shared::ActionWindow,
) -> AppResult<LifecycleResult> {
    execute_with_port_selection(runtime, command, data, window, None)
}

pub(crate) fn execute_with_port_selection(
    runtime: &SharedRuntimeExecutable,
    command: &ProcessCommand,
    data: &Path,
    window: shared::ActionWindow,
    saved_port_home: Option<&Path>,
) -> AppResult<LifecycleResult> {
    std::thread::scope(|s| {
        s.spawn(|| {
            tauri::async_runtime::block_on(execute_async(
                runtime,
                command,
                data,
                window,
                saved_port_home,
            ))
        })
        .join()
        .map_err(unknown)?
    })
}
#[allow(
    clippy::await_holding_lock,
    reason = "the retained owner stays exclusive across observation and stop; callers use try_lock and refuse contention"
)]
async fn execute_async(
    runtime: &SharedRuntimeExecutable,
    command: &ProcessCommand,
    data: &Path,
    window: shared::ActionWindow,
    saved_port_home: Option<&Path>,
) -> AppResult<LifecycleResult> {
    window.remaining()?;
    let entry = slot(
        runtime,
        &command.environment.opencodex_home,
        command.action == LifecycleAction::Start,
    )?;
    let mut guard = entry.owner.try_lock().map_err(unknown)?;
    entry.cancel.store(false, Ordering::SeqCst);
    // A Start or Restart releases an already stopped owner and continues below
    // as an ordinary Start against the same action window.
    let mut action = command.action;
    if let Some(owner) = guard.as_mut() {
        if !same(&owner.profile, &command.working_directory) || !same(owner.data_pin.path(), data) {
            return Err(unknown(()));
        }
        if owner.stopped {
            // The retained owner proved normal exit. Only a successor Start or
            // Restart may release it and create a new owner; a repeat Stop has
            // nothing live to stop and must not be reported as a new proof.
            if matches!(action, LifecycleAction::Stop) {
                return Err(fail(
                    "windows024_already_stopped",
                    "本次原生拥有者已确认正常退出，重复停止不重新宣告",
                ));
            }
            *guard = None;
        } else {
            match action {
                LifecycleAction::Start => {
                    return owner
                        .observe(window.deadline())
                        .await
                        .map(|_| LifecycleResult::Started)
                        .map_err(unknown);
                }
                LifecycleAction::Stop => {
                    owner.stop(window.stop_deadline()).await?;
                    return Ok(LifecycleResult::Stopped);
                }
                LifecycleAction::Restart => {
                    owner.stop(window.stop_deadline()).await?;
                    *guard = None;
                }
            }
        }
        action = LifecycleAction::Start;
    }
    if action != LifecycleAction::Start {
        return Err(unknown(()));
    }
    let home = &command.environment.opencodex_home;
    if saved_port_home.is_some_and(|saved_home| saved_home != home) {
        return Err(unknown(()));
    }
    // Keep early refusals read-only, including on a root with no lock file.
    runtime_records_absent(home)?;
    window.remaining()?;
    read_port_without_listener(data, home)?;
    if saved_port_home.is_none() {
        require_port_without_listener(command.requested_port)?;
    }
    let lock_path = port_lock_path(data)?;
    let preflight_program = match fs::symlink_metadata(lock_path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let program = select_idle_program(runtime, window.deadline())?;
            let data_pin = native::PinnedDirectory::open_private(data).map_err(unknown)?;
            let home_pin = native::PinnedDirectory::open_private(home).map_err(unknown)?;
            idle_registration(&data_pin, &home_pin, &program.pin, window.deadline())?;
            program.verify_entry(runtime)?;
            program.require_images_idle(window.deadline())?;
            Some(program)
        }
        Err(error) => return Err(unknown(error)),
        Ok(_) => None,
    };
    // Both routes take the same lock. The guard lives until this action returns,
    // including suspended creation, resume and the first positive observation.
    let settings = port::PortSettingsGuard::lock_for_start(data, home, window.deadline())?;
    let idle = prove_managed_home_idle(
        runtime,
        home,
        data,
        || !entry.cancel.load(Ordering::SeqCst),
        window.deadline(),
        || settings.read(),
        preflight_program,
    )?;
    if !same(
        &command.working_directory,
        &platform::home_dir().ok_or_else(|| unknown(()))?,
    ) {
        return Err(unknown(()));
    }
    let mut launch = command.clone();
    launch.action = action;
    let port_plan = saved_port_home.map(|_| settings.plan_start()).transpose()?;
    if let Some(port_plan) = &port_plan {
        launch.requested_port = Some(port_plan.port());
    }
    let IdleProgram { root, selected, .. } = &idle.program;
    let plan = shared::LaunchPlan::prepare(runtime, &launch, window.deadline())?;
    if plan.program_root() != root.as_path() {
        return Err(unknown(()));
    }
    plan.verify_full(runtime)?;
    let pins = [
        &selected.paths.node,
        &selected.paths.bun,
        &selected.script,
        &selected
            .paths
            .package_root
            .join("node_modules/bun/bin/bun.exe"),
    ]
    .iter()
    .map(|p| OpenOptions::new().read(true).share_mode(1).open(p))
    .collect::<std::io::Result<Vec<_>>>()
    .map_err(unknown)?;
    plan.check_current(runtime)?;
    idle.recheck(data, home, window.deadline())?;
    let current = settings.read()?;
    if current.revision != idle.settings_revision || entry.cancel.load(Ordering::SeqCst) {
        return Err(unknown(()));
    }
    if let Some(port_plan) = &port_plan {
        require_reserved_listener(current.port, port_plan.port())?;
    } else {
        require_port_without_listener(launch.requested_port)?;
    }
    window.remaining()?;
    let outputs = launch_outputs(data)?;
    let preimage = port_plan
        .as_ref()
        .map(|plan| plan.capture_preimage())
        .transpose()?;
    let mut registration = Registration::open(
        &idle.data_pin,
        &idle.home_pin,
        &idle.program.pin,
        window.deadline(),
    )
    .map_err(registration_error)?;
    let pending = registration
        .begin(idle.registration, window.deadline())
        .map_err(registration_error)?;
    let generation = pending.generation();
    let restore_port = || {
        if let Some(preimage) = preimage {
            preimage.restore().map_err(std::io::Error::other)?;
        } else if settings.read().map_err(std::io::Error::other)?.revision != current.revision {
            return Err(std::io::Error::other("port revision changed"));
        }
        Ok(())
    };
    let before_creation = (|| {
        let settings_revision = match port_plan {
            Some(port_plan) => port_plan.commit()?.revision,
            None => current.revision.clone(),
        };
        plan.check_current(runtime)?;
        check_home_binding(data, home)?;
        runtime_records_absent(home)?;
        let saved_port = settings.read()?;
        if saved_port.revision != settings_revision || entry.cancel.load(Ordering::SeqCst) {
            return Err(unknown(()));
        }
        require_port_without_listener(saved_port.port)?;
        if launch.requested_port != saved_port.port {
            require_port_without_listener(launch.requested_port)?;
        }
        window.remaining()?;
        Ok(settings_revision)
    })();
    let rollback_error = |registration: &mut Registration<'_>, rollback, error| match registration
        .record_no_creation_rollback(rollback, window.deadline(), restore_port)
    {
        Ok(()) => error,
        Err(rollback) => fail(
            "windows024_rollback_unconfirmed",
            &format!("启动失败：{error}；回退未确认，保留未决登记：{rollback}"),
        ),
    };
    let settings_revision = match before_creation {
        Ok(revision) => revision,
        Err(error) => {
            return Err(rollback_error(
                &mut registration,
                pending.cancel_before_creation(),
                error,
            ))
        }
    };
    let native = match create_supervised(&mut registration, pending, &plan, &outputs) {
        Ok(native) => native,
        Err(RegisteredCreationError::NotCreated { error, rollback }) => {
            return Err(rollback_error(
                &mut registration,
                rollback,
                fail(
                    "windows024_not_created",
                    &format!("挂起进程未创建：{error}"),
                ),
            ));
        }
        Err(error) => return Err(creation_error(error)),
    };
    drop(registration);
    *guard = Some(Owner {
        runtime: runtime.clone(),
        selected: idle.program.selected,
        root: idle.program.root,
        profile: plan.user_profile().into(),
        home: plan.opencodex_home().into(),
        data_pin: idle.data_pin,
        home_pin: idle.home_pin,
        program_pin: idle.program.pin,
        generation,
        launch,
        settings_revision,
        native,
        service: None,
        original_listeners: None,
        restart_eligible: false,
        stopped: false,
        stage: "created-suspended",
        _outputs: outputs,
        _pins: pins,
    });
    let owner = guard.as_mut().unwrap();
    plan.check_current(runtime)?;
    check_home_binding(data, home)?;
    runtime_records_absent(home)?;
    let saved_port = settings.read()?;
    if saved_port.revision != owner.settings_revision
        || owner.registration_state(window.deadline())? != RegistrationState::Pending(generation)
    {
        return Err(unknown(()));
    }
    require_port_without_listener(saved_port.port)?;
    if owner.launch.requested_port != saved_port.port {
        require_port_without_listener(owner.launch.requested_port)?;
    }
    resume_until_ready(owner, &entry.cancel, window.deadline()).await?;
    if owner.restart_eligible {
        let entry = Arc::clone(&entry);
        std::thread::Builder::new()
            .name("windows024-restart".into())
            .spawn(move || supervise_restarts(entry, generation))
            .map_err(unknown)?;
    }
    Ok(LifecycleResult::Started)
}
pub(crate) fn cancel_profile(profile: &Path) {
    if let Ok(registry) = OWNERS.get_or_init(Default::default).lock() {
        for entry in registry.iter().filter(|s| same(&s.profile, profile)) {
            entry.cancel.store(true, Ordering::SeqCst);
        }
    }
}
#[cfg(test)]
pub(crate) fn release_stopped_owner_for_test(
    runtime: &SharedRuntimeExecutable,
    home: &Path,
) -> AppResult<()> {
    let mut registry = OWNERS
        .get_or_init(Default::default)
        .lock()
        .map_err(unknown)?;
    let index = registry
        .iter()
        .position(|slot| Arc::ptr_eq(&slot.runtime, runtime) && same(&slot.home, home))
        .ok_or_else(|| unknown(()))?;
    let mut owner = registry[index].owner.try_lock().map_err(unknown)?;
    let retained = owner.as_mut().ok_or_else(|| unknown(()))?;
    if !retained.stopped
        || !retained
            .native
            .family_state()
            .map_err(unknown)?
            .complete_exit()
    {
        return Err(unknown(()));
    }
    drop(owner);
    registry.remove(index);
    Ok(())
}
fn status_error(error: AppError) -> CollectError {
    match error {
        AppError::Timeout => CollectError::Timeout,
        _ => CollectError::Unreachable,
    }
}

// Exercise retained-owner observation without a bound idle context.
#[cfg(test)]
pub(crate) async fn status(
    runtime: &SharedRuntimeExecutable,
    home: &Path,
    deadline: Instant,
) -> Result<serde_json::Value, CollectError> {
    status_with_context(runtime, home, None, || true, deadline).await
}

fn lookup(runtime: &SharedRuntimeExecutable, home: &Path) -> SlotLookup {
    let Some(root) = runtime.managed_installation_root() else {
        return SlotLookup::ConflictingRoot;
    };
    let Ok(registry) = OWNERS.get_or_init(Default::default).try_lock() else {
        return SlotLookup::ConflictingRoot;
    };
    lookup_slot(&registry, runtime, &root, home)
}

struct IdlePortLock {
    path: PathBuf,
    handle: Option<File>,
}

impl IdlePortLock {
    fn recheck(&self) -> AppResult<()> {
        if self.handle.is_none() {
            // A writer may have created and released the lock since the first
            // read. Reject the observation even if no writer holds it now.
            match fs::symlink_metadata(&self.path) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                _ => return Err(unknown(())),
            }
        }
        Ok(())
    }
}

fn port_lock_path(data: &Path) -> AppResult<PathBuf> {
    let target = data.join("manager-state/runtime-port-settings.json");
    let path = locking::lock_path_for(&target);
    crate::modules::backup::safety::check_path(data, &path, true)?;
    Ok(path)
}

fn open_idle_port_lock(data: &Path) -> AppResult<IdlePortLock> {
    let path = port_lock_path(data)?;
    // Status must not create the lock file or its parent on a fresh root.
    let handle = match OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(3) // FILE_SHARE_READ | FILE_SHARE_WRITE; keep the lock file in place
        .custom_flags(0x00200000) // FILE_FLAG_OPEN_REPARSE_POINT
        .open(&path)
    {
        Ok(file) => {
            use std::os::windows::fs::MetadataExt;
            if file.metadata().map_err(unknown)?.file_attributes() & 0x410 != 0 {
                return Err(unknown(()));
            }
            file.try_lock().map_err(unknown)?;
            Some(file)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(unknown(error)),
    };
    Ok(IdlePortLock { path, handle })
}

fn read_port_without_listener(data: &Path, home: &Path) -> AppResult<port::Snapshot> {
    let settings = port::load(data, home)?;
    require_port_without_listener(settings.port)?;
    Ok(settings)
}

#[cfg(test)]
fn read_idle_port(data: &Path, home: &Path) -> AppResult<port::Snapshot> {
    let lock = open_idle_port_lock(data)?;
    let settings = read_port_without_listener(data, home)?;
    lock.recheck()?;
    Ok(settings)
}

fn require_port_without_listener(port: Option<u16>) -> AppResult<()> {
    if native::tcp_listeners()
        .map_err(unknown)?
        .iter()
        .any(|row| Some(row.port) == port)
    {
        return Err(fail(
            "windows024_unowned_listener",
            "无法确认已配置端口的监听归属",
        ));
    }
    Ok(())
}

fn require_reserved_listener(saved: Option<u16>, reserved: u16) -> AppResult<()> {
    let rows = native::tcp_listeners().map_err(unknown)?;
    let mut relevant = rows
        .iter()
        .filter(|row| Some(row.port) == saved || row.port == reserved);
    if relevant.next().is_some_and(|row| {
        row.port == reserved
            && row.pid == std::process::id()
            && row.family == native::ListenerFamily::Ipv4
            && row.address == std::net::Ipv4Addr::LOCALHOST
            && row.scope_id == 0
    }) && relevant.next().is_none()
    {
        return Ok(());
    }
    Err(fail(
        "windows024_unowned_listener",
        "无法确认本次保留端口的监听归属",
    ))
}

struct IdleProgram {
    root: PathBuf,
    selected: program_selection::SelectedProgram,
    pin: native::PinnedDirectory,
}

impl IdleProgram {
    fn verify_current(&self) -> AppResult<()> {
        program_selection::verify_current(&self.root, &self.selected)
    }

    fn verify_entry(&self, runtime: &SharedRuntimeExecutable) -> AppResult<()> {
        if self.selected.image.version != "2.99.0"
            || runtime.executable().as_ref() != Some(&self.selected.stable_entry)
        {
            return Err(unknown(()));
        }
        Ok(())
    }

    fn require_images_idle(&self, deadline: Instant) -> AppResult<()> {
        let paths = &self.selected.paths;
        let bundled_bun = paths.package_root.join("node_modules/bun/bin/bun.exe");
        native::require_images_idle(
            &self.pin,
            &[&paths.node, &paths.bun, &bundled_bun],
            deadline,
        )
        .map_err(|error| {
            #[cfg(test)]
            eprintln!("managed HOME idle: process snapshot: {error:?}");
            if error.kind() == std::io::ErrorKind::TimedOut {
                AppError::Timeout
            } else {
                unknown(error)
            }
        })
    }
}

fn select_idle_program(
    runtime: &SharedRuntimeExecutable,
    deadline: Instant,
) -> AppResult<IdleProgram> {
    let root = runtime
        .managed_installation_root()
        .ok_or_else(|| unknown(()))?;
    let pin = native::PinnedDirectory::open_private(&root)
        .map_err(unknown)
        .inspect_err(idle_stage("pin program root"))?;
    let selected = program_selection::read_complete_until(
        &root,
        data_root::layout::Platform::Windows,
        "win32-x64",
        deadline,
    )
    .and_then(|selected| selected.ok_or_else(|| unknown(())))
    .inspect_err(idle_stage("verify complete program"))?;
    Ok(IdleProgram {
        root,
        selected,
        pin,
    })
}

fn idle_stage(name: &'static str) -> impl FnOnce(&AppError) {
    move |error| {
        #[cfg(test)]
        eprintln!("managed HOME idle: {name}: {error:?}");
        #[cfg(not(test))]
        let _ = (name, error);
    }
}

fn check_home_binding(data: &Path, home: &Path) -> AppResult<()> {
    let binding = data_root::load_runtime_config(data)?;
    if !data_root::runtime_binding_matches(&binding, data, home) {
        return Err(unknown(()));
    }
    Ok(())
}

struct IdleProof {
    data_pin: native::PinnedDirectory,
    home_pin: native::PinnedDirectory,
    program: IdleProgram,
    settings_revision: String,
    registration: RegistrationState,
}

impl IdleProof {
    fn recheck(&self, data: &Path, home: &Path, deadline: Instant) -> AppResult<()> {
        self.program
            .verify_current()
            .inspect_err(idle_stage("program freshness"))?;
        check_home_binding(data, home).inspect_err(idle_stage("HOME binding freshness"))?;
        for pin in [&self.data_pin, &self.home_pin, &self.program.pin] {
            pin.recheck()
                .map_err(unknown)
                .inspect_err(idle_stage("directory freshness"))?;
        }
        let state = idle_registration(&self.data_pin, &self.home_pin, &self.program.pin, deadline)?;
        if state != self.registration {
            return Err(unknown(())).inspect_err(idle_stage("changed registration generation"));
        }
        runtime_records_absent(home).inspect_err(idle_stage("final records"))
    }
}

fn idle_registration(
    data: &native::PinnedDirectory,
    home: &native::PinnedDirectory,
    program: &native::PinnedDirectory,
    deadline: Instant,
) -> AppResult<RegistrationState> {
    let state = Registration::observe(data, home, program, deadline)
        .map_err(registration_error)
        .inspect_err(idle_stage("HOME registration"))?;
    if matches!(state, RegistrationState::Pending(_)) {
        return Err(fail("windows024_owner_unknown", "HOME 启动登记尚未闭合"))
            .inspect_err(idle_stage("pending HOME registration"));
    }
    Ok(state)
}

fn prove_managed_home_idle(
    runtime: &SharedRuntimeExecutable,
    home: &Path,
    data: &Path,
    idle_observation_allowed: impl Fn() -> bool,
    deadline: Instant,
    read_port_settings: impl Fn() -> AppResult<port::Snapshot>,
    preflight_program: Option<IdleProgram>,
) -> AppResult<IdleProof> {
    let stage = idle_stage;
    let check = || {
        budget(deadline)?;
        if !idle_observation_allowed() {
            return Err(unknown(()));
        }
        runtime_records_absent(home)
    };
    check().inspect_err(stage("initial records and mutation gate"))?;
    let read_idle_settings = || {
        let settings = read_port_settings()?;
        require_port_without_listener(settings.port)?;
        Ok(settings)
    };
    let proof = collect_home_idle_evidence(
        runtime,
        home,
        data,
        deadline,
        read_idle_settings,
        preflight_program,
    )?;
    // Retain the image scan until supported GUI and CLI creation paths all
    // hold the same lock and write the HOME registration before creation.
    proof
        .program
        .require_images_idle(deadline)
        .inspect_err(stage("process snapshot"))?;
    proof.recheck(data, home, deadline)?;
    if read_idle_settings()
        .inspect_err(stage("port settings freshness"))?
        .revision
        != proof.settings_revision
    {
        return Err(unknown(())).inspect_err(stage("changed port settings revision"));
    }
    check().inspect_err(stage("final records and mutation gate"))?;
    Ok(proof)
}

fn collect_home_idle_evidence(
    runtime: &SharedRuntimeExecutable,
    home: &Path,
    data: &Path,
    deadline: Instant,
    read_idle_settings: impl FnOnce() -> AppResult<port::Snapshot>,
    preflight_program: Option<IdleProgram>,
) -> AppResult<IdleProof> {
    let stage = idle_stage;
    let data_pin = native::PinnedDirectory::open_private(data)
        .map_err(unknown)
        .inspect_err(stage("pin Desktop data root"))?;
    let home_pin = native::PinnedDirectory::open_private(home)
        .map_err(unknown)
        .inspect_err(stage("pin HOME"))?;
    check_home_binding(data, home).inspect_err(stage("HOME binding"))?;
    let settings = read_idle_settings().inspect_err(stage("port settings readback"))?;
    let program = if let Some(program) = preflight_program {
        program.verify_current()?;
        program
    } else {
        select_idle_program(runtime, deadline)?
    };
    let registration = idle_registration(&data_pin, &home_pin, &program.pin, deadline)?;
    program
        .verify_entry(runtime)
        .inspect_err(stage("program entry"))?;
    Ok(IdleProof {
        data_pin,
        home_pin,
        program,
        settings_revision: settings.revision,
        registration,
    })
}

#[allow(
    clippy::await_holding_lock,
    reason = "status verifies the same retained owner throughout observation; try_lock refuses contention"
)]
pub(crate) async fn status_with_context(
    runtime: &SharedRuntimeExecutable,
    home: &Path,
    data_root: Option<&Path>,
    mutation_in_progress: impl Fn() -> bool,
    deadline: Instant,
) -> Result<serde_json::Value, CollectError> {
    budget(deadline).map_err(status_error)?;
    let observe_idle = |slot_still_idle: &dyn Fn() -> bool| {
        let data = data_root.ok_or(CollectError::Unreachable)?;
        let lock = open_idle_port_lock(data)
            .inspect_err(idle_stage("port settings lock"))
            .map_err(status_error)?;
        prove_managed_home_idle(
            runtime,
            home,
            data,
            || !mutation_in_progress() && slot_still_idle(),
            deadline,
            || port::load(data, home),
            None,
        )
        .map_err(status_error)?;
        lock.recheck().map_err(status_error)?;
        budget(deadline).map_err(status_error)?;
        Err(CollectError::ManagedHomeIdle)
    };
    let entry = match lookup(runtime, home) {
        SlotLookup::Matching(entry) => entry,
        SlotLookup::ConflictingRoot => return Err(CollectError::Unreachable),
        SlotLookup::NoMatchingSlot => {
            return observe_idle(&|| matches!(lookup(runtime, home), SlotLookup::NoMatchingSlot));
        }
    };
    let mut guard = entry
        .owner
        .try_lock()
        .map_err(|_| CollectError::Unreachable)?;
    let Some(owner) = guard.as_mut() else {
        // A refused Start can leave an empty slot. Hold its guard throughout
        // the proof so a new local Start cannot use the slot during observation.
        return observe_idle(&|| true);
    };
    if owner.stopped {
        let (_, port, _) = owner.service.as_ref().ok_or(CollectError::Unreachable)?;
        owner.source_identity(deadline).map_err(status_error)?;
        check_home_binding(owner.data_pin.path(), home).map_err(status_error)?;
        if owner.registration_state(deadline).map_err(status_error)?
            != RegistrationState::Closed(owner.generation)
        {
            return Err(CollectError::Unreachable);
        }
        if !owner
            .native
            .family_state()
            .map_err(|_| CollectError::Unreachable)?
            .complete_exit()
            || owner.original_listeners.as_ref().is_none_or(|s| {
                native::listener_exit_readback(s, *port).map_or(true, |r| !r.is_empty())
            })
            || runtime_records_absent(home).is_err()
        {
            return Err(CollectError::Unreachable);
        }
        budget(deadline).map_err(status_error)?;
        return Ok(
            serde_json::json!({"status":"stopped","ready":false,"protection":"retained-job","rebootSafe":false}),
        );
    }
    owner.observe(deadline).await
}

#[cfg(test)]
#[path = "windows_official_lifecycle024_tests.rs"]
mod tests;
