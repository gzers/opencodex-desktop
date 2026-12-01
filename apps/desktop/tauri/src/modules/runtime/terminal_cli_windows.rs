//! Windows branch of the same terminal command, registration and pending action.
//! Registry I/O is native in production; isolated tests supply memory facts.
use super::terminal_cli_path as policy;
use super::*;
#[cfg(windows)]
use crate::modules::ipc::{IpcCommand, IpcErrorCode, IpcRequest, IpcResponse, MAX_IPC_FRAME_BYTES};
use policy::{PathEdit, PathValue};

#[cfg(windows)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Route<'a> {
    OfficialRead(&'a [OsString]),
    Lifecycle(IpcCommand),
}

/// Match entire 2.99.0 argv forms, including arity. Never let upstream ignore
/// an extra operand or reinterpret a trailing help flag on a mutable command.
#[cfg(windows)]
pub(super) fn classify(args: &[OsString]) -> AppResult<Route<'_>> {
    let words = args
        .iter()
        .map(|arg| arg.to_str())
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| fail("终端参数编码无效"))?;
    match words.as_slice() {
        ["start"] => Ok(Route::Lifecycle(IpcCommand::Start)),
        ["stop"] => Ok(Route::Lifecycle(IpcCommand::Stop)),
        ["restart"] => Ok(Route::Lifecycle(IpcCommand::Restart)),
        []
        | ["help" | "-h" | "--help" | "version" | "-v" | "--version"]
        | ["help" | "-h" | "--help", "--all"]
        | ["status" | "resolve"]
        | ["status" | "resolve", "--json"]
        | ["config", "get", "port"]
        | ["config", "get", "port", "--json"] => Ok(Route::OfficialRead(args)),
        _ => Err(fail("此命令或参数未获受管终端入口支持")),
    }
}

#[cfg(windows)]
pub(super) fn run(c: &Context, route: Route<'_>, started: u64) -> AppResult<i32> {
    let args = match route {
        Route::Lifecycle(command) => return lifecycle(c, command, started),
        Route::OfficialRead(args) => args,
    };
    let (target, platform) = program_layout::host_target()?;
    let selected = program_selection::read_complete(&c.program_root, platform, target)?
        .ok_or_else(|| fail("当前运行程序未就绪"))?;
    if selected.selection.version != "2.99.0"
        || selected.image.official_archive_sha256
            != crate::modules::runtime::windows_lifecycle024_contract::OFFICIAL_PACKAGE_SHA256
    {
        return Err(fail("当前运行包与终端只读命令的固定版本不符"));
    }
    Ok(official_read_command(c, &selected.paths, args)
        .status()
        .map_err(io)?
        .code()
        .unwrap_or(1))
}

#[cfg(windows)]
fn official_read_command(
    c: &Context,
    paths: &program_layout::RuntimeVersionPaths,
    args: &[OsString],
) -> Command {
    // The published Node bootstrap can restore an npm backup or install Bun
    // even for help. Enter its official CLI child directly in the admitted image.
    let script = paths
        .package_root
        .join(crate::modules::runtime::install::PACKAGE_SUBPATH)
        .join("src/cli/index.ts");
    let mut process = Command::new(&paths.bun);
    process.env_clear();
    platform::apply_user_environment(&mut process, Some(c.user_profile.as_os_str()));
    // Keep the caller's console handles. Use the admitted package directory so
    // Bun does not interpret an unrelated working directory's bunfig or .env.
    use std::os::windows::process::CommandExt;
    process
        .creation_flags(0)
        .current_dir(&paths.package_root)
        .env(
            "PATH",
            platform::controlled_path(paths.node.parent().map(Path::to_path_buf), None),
        )
        .env("OPENCODEX_HOME", &c.opencodex_home)
        .env(
            "CODEX_HOME",
            crate::modules::process::client_home(&c.opencodex_home),
        )
        .env("OCX_BUN_RUNTIME_SOURCE", "override")
        // The Node launcher's path.resolve uses native separators, which the
        // official status command prints verbatim in both output formats.
        .env(
            "OCX_BUN_RUNTIME_PATH",
            paths.bun.components().collect::<PathBuf>(),
        )
        .env("BUN_RUNTIME_TRANSPILER_CACHE_PATH", "0")
        .env("OPENCODEX_CODEX_SHIM_AUTO_RESTORE", "0")
        .env("OCX_NO_DESKTOP_HANDOFF", "1")
        .args(["--config=NUL", "--no-env-file", "--no-install"])
        .arg(script)
        .args(args);
    process
}

#[cfg(windows)]
fn tray_request(c: &Context, command: IpcCommand, deadline_tick_ms: u64) -> AppResult<IpcRequest> {
    let path = |p: &Path| {
        p.to_str()
            .map(str::to_owned)
            .ok_or_else(|| fail("IPC 绑定路径编码无效"))
    };
    Ok(IpcRequest {
        request_id: format!("req_{}", uuid::Uuid::new_v4()),
        command,
        args: [
            ("desktop_root".into(), path(&c.desktop_root)?),
            ("opencodex_home".into(), path(&c.opencodex_home)?),
            ("deadline_tick_ms".into(), deadline_tick_ms.to_string()),
        ]
        .into(),
        confirm: command.requires_confirm(),
        contract_version: crate::modules::ipc::CONTRACT_VERSION,
        secret: None,
    })
}

/// Check both the peer account and the executable the OS reports for this
/// pipe. Keep the process handle until the identity checks finish.
#[cfg(windows)]
fn authenticate(
    pipe: &tokio::net::windows::named_pipe::NamedPipeClient,
    expected_exe: &Path,
) -> std::io::Result<()> {
    use std::os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    };
    use windows_sys::Win32::{
        Foundation::HANDLE,
        System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
        },
    };
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetNamedPipeServerProcessId(pipe: HANDLE, pid: *mut u32) -> i32;
    }
    let handle = pipe.as_raw_handle();
    let mut pid = 0;
    if unsafe { GetNamedPipeServerProcessId(handle, &mut pid) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    let process = unsafe { OwnedHandle::from_raw_handle(process) };
    crate::infrastructure::windows_startup_root::user_scope::verify_pipe_server(handle)?;
    let mut name = vec![0u16; 32768];
    let mut len = name.len() as u32;
    if unsafe {
        QueryFullProcessImageNameW(process.as_raw_handle(), 0, name.as_mut_ptr(), &mut len)
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }
    let actual = PathBuf::from(OsString::from_wide(&name[..len as usize]));
    if actual.canonicalize()? != expected_exe.canonicalize()? {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    Ok(())
}

#[cfg(windows)]
async fn exchange(
    stream: &mut (impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin),
    request: &IpcRequest,
) -> Result<serde_json::Value, IpcErrorCode> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let invalid = IpcErrorCode::ValidationFailed;
    // Once delivery starts, a disconnect leaves the outcome unknown.
    let interrupted = IpcErrorCode::ExecutionFailed;
    let bytes = serde_json::to_vec(request).map_err(|_| invalid)?;
    if bytes.len() > MAX_IPC_FRAME_BYTES {
        return Err(invalid);
    }
    stream
        .write_u64(bytes.len() as u64)
        .await
        .map_err(|_| interrupted)?;
    stream.write_all(&bytes).await.map_err(|_| interrupted)?;
    stream.flush().await.map_err(|_| interrupted)?;
    let len = stream.read_u64().await.map_err(|_| interrupted)?;
    if !(1..=MAX_IPC_FRAME_BYTES as u64).contains(&len) {
        return Err(invalid);
    }
    let mut bytes = vec![0; len as usize];
    stream
        .read_exact(&mut bytes)
        .await
        .map_err(|_| interrupted)?;
    let response: IpcResponse<serde_json::Value> =
        serde_json::from_slice(&bytes).map_err(|_| invalid)?;
    if response.request_id != request.request_id {
        return Err(invalid);
    }
    match (response.ok, response.data, response.error) {
        (true, Some(data), None) => {
            let status = match request.command {
                IpcCommand::Start => "started",
                IpcCommand::Stop => "stopped",
                IpcCommand::Restart => "restarted",
                _ => return Err(invalid),
            };
            if data != serde_json::json!({"status":status}) {
                return Err(invalid);
            }
            Ok(data)
        }
        (false, None, Some(error)) => Err(error.code),
        _ => Err(invalid),
    }
}

#[cfg(windows)]
async fn send_to_tray(
    pipe_name: &str,
    expected_exe: &Path,
    request: &IpcRequest,
) -> Result<serde_json::Value, IpcErrorCode> {
    use tokio::net::windows::named_pipe::ClientOptions;
    let tick = request
        .tray_binding()?
        .ok_or(IpcErrorCode::ValidationFailed)?
        .deadline_tick_ms;
    // Sample the local clock first so a scheduling delay between clock reads
    // can only shorten the wait. The absolute tick in the frame stays fixed.
    let now = tokio::time::Instant::now();
    let remaining_ms = tick.saturating_sub(crate::modules::ipc::windows_boot_tick_ms());
    if remaining_ms == 0 {
        return Err(IpcErrorCode::Timeout);
    }
    let deadline = now + std::time::Duration::from_millis(remaining_ms);
    let expected_exe = expected_exe.to_owned();
    let pipe_name = pipe_name.to_owned();
    tokio::time::timeout_at(deadline, async {
        // The OS image lookup and path resolution are synchronous. A timed-out
        // lookup can only drop its pipe; the worker never receives request bytes.
        let mut pipe = tokio::task::spawn_blocking(move || {
            let pipe = ClientOptions::new()
                .open(pipe_name)
                .map_err(|e| match e.kind() {
                    std::io::ErrorKind::PermissionDenied => IpcErrorCode::AccessDenied,
                    _ => IpcErrorCode::InstanceOffline,
                })?;
            authenticate(&pipe, &expected_exe).map_err(|_| IpcErrorCode::AccessDenied)?;
            Ok(pipe)
        })
        .await
        .map_err(|_| IpcErrorCode::InternalError)??;
        if tokio::time::Instant::now() >= deadline
            || crate::modules::ipc::windows_boot_tick_ms() >= tick
        {
            return Err(IpcErrorCode::Timeout);
        }
        exchange(&mut pipe, request).await
    })
    .await
    .map_err(|_| IpcErrorCode::Timeout)?
}

#[cfg(windows)]
fn invocation_deadline(
    command: IpcCommand,
    entry_tick_ms: u64,
    launcher_tick: Option<&std::ffi::OsStr>,
) -> Result<u64, IpcErrorCode> {
    use crate::modules::process;
    // Direct ocxd forwarding starts here. The PATH launcher overwrites the
    // private child environment value before spawning ocxd.
    let started = match launcher_tick {
        Some(value) => value
            .to_str()
            .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|tick| *tick <= entry_tick_ms)
            .ok_or(IpcErrorCode::ValidationFailed)?,
        None => entry_tick_ms,
    };
    let budget = match command {
        IpcCommand::Start => process::runner_start_timeout(),
        IpcCommand::Stop => process::stop_timeout(),
        IpcCommand::Restart => process::restart_limit(),
        _ => return Err(IpcErrorCode::ValidationFailed),
    };
    let deadline = started
        .checked_add(budget.as_millis() as u64)
        .ok_or(IpcErrorCode::ValidationFailed)?;
    if deadline <= entry_tick_ms {
        return Err(IpcErrorCode::Timeout);
    }
    Ok(deadline)
}

#[cfg(windows)]
fn lifecycle(c: &Context, command: IpcCommand, entry_tick_ms: u64) -> AppResult<i32> {
    use crate::modules::ipc;
    let launcher_tick = std::env::var_os("OCXD_PATH_STARTED_TICK_MS");
    let deadline = match invocation_deadline(command, entry_tick_ms, launcher_tick.as_deref()) {
        Ok(tick) => tick,
        Err(code) => {
            eprintln!("{}", ipc::error_message(code));
            return Ok(code.exit_code());
        }
    };
    let request = tray_request(c, command, deadline)?;
    let pipe_name = ipc::endpoint::pipe_name()?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()
        .map_err(io)?;
    let result = runtime.block_on(send_to_tray(&pipe_name, &c.manager_executable, &request));
    runtime.shutdown_background();
    match result {
        Ok(data) => {
            println!("{data}");
            Ok(0)
        }
        Err(code) => {
            eprintln!("{}", ipc::error_message(code));
            Ok(code.exit_code())
        }
    }
}

#[cfg(all(test, windows))]
#[path = "terminal_cli_windows_dispatch_tests.rs"]
mod dispatch_tests;
const SCHEMA: u32 = 3;
const ENTRY_KIND: &str = "installer-native-exe";
const ENTRY_SOURCE: &str = "ocx-native-entry.json";
// W0 PrivateRecord admits at most 1MiB. Bound the entire Windows transaction
// before publication so a successful write always remains readable/recoverable.
const PRIVATE_MAX: usize = 1024 * 1024;
// Installer-produced provenance is a current-install source, not a persisted
// runtime image seal. Every action holds its manifest and EXE handles and binds
// the preview to their current content/file identities. Installed registration
// deliberately stores no permanent binary hash, allowing normal installer upgrades.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EntryFacts {
    manifest_sha256: String,
    files: std::collections::BTreeMap<String, (u64, u64, String)>,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct InstallSource {
    schema_version: u32,
    package: String,
    version: String,
    entry_kind: String,
    files: std::collections::BTreeMap<String, String>,
}
pub(super) struct EntryPin {
    files: Vec<fs::File>,
    facts: EntryFacts,
    #[cfg(windows)]
    _parent: crate::infrastructure::windows_official_runtime024::PinnedDirectory,
}
impl EntryPin {
    fn open(c: &Context) -> AppResult<Self> {
        #[cfg(windows)]
        let parent = crate::infrastructure::windows_official_runtime024::PinnedDirectory::open(
            &c.program_root,
        )
        .map_err(io)?;
        fn open(c: &Context, name: &str) -> AppResult<fs::File> {
            let path = c.program_root.join(name);
            safety::check_path(&c.program_root, &path, false)?;
            #[cfg(windows)]
            let file = {
                use std::os::windows::fs::OpenOptionsExt;
                fs::OpenOptions::new()
                    .read(true)
                    .share_mode(1)
                    .custom_flags(0x00200000)
                    .open(&path)
                    .map_err(io)?
            };
            #[cfg(not(windows))]
            let file = safety::open_file(&path, false)?;
            safety::require_single_link(&file)?;
            if file.metadata().map_err(io)?.len() > 128 * 1024 * 1024 {
                return Err(fail("安装入口超出读取上限"));
            }
            Ok(file)
        }
        fn bytes(file: &fs::File) -> AppResult<Vec<u8>> {
            use std::io::{Seek, SeekFrom};
            let mut f = file;
            f.seek(SeekFrom::Start(0)).map_err(io)?;
            let mut b = Vec::new();
            f.take(128 * 1024 * 1024 + 1)
                .read_to_end(&mut b)
                .map_err(io)?;
            if b.len() > 128 * 1024 * 1024 {
                return Err(fail("安装入口读取超过上限"));
            }
            Ok(b)
        }
        let manifest = open(c, ENTRY_SOURCE)?;
        let raw = bytes(&manifest)?;
        if raw.len() > 64 * 1024 {
            return Err(fail("安装入口来源记录过大"));
        }
        let source: InstallSource = decode(&raw)?;
        if source.schema_version != 1
            || source.package != "opencodex-desktop"
            || source.version != env!("CARGO_PKG_VERSION")
            || source.entry_kind != ENTRY_KIND
            || source.files.len() != 2
        {
            return Err(fail("原生入口安装来源未确认"));
        }
        let mut files = vec![manifest];
        let mut facts = std::collections::BTreeMap::new();
        for name in ["ocx.exe", "ocxd.exe"] {
            let f = open(c, name)?;
            let raw = bytes(&f)?;
            #[cfg(windows)]
            if raw.len() < 64 || &raw[..2] != b"MZ" {
                return Err(fail("安装入口不是原生程序"));
            }
            let sha = hash::sha256_hex(&raw);
            if source.files.get(name) != Some(&sha) {
                return Err(fail("原生入口与当前安装来源不符"));
            }
            #[cfg(windows)]
            let (volume, index) = {
                use std::os::windows::io::AsRawHandle;
                use windows_sys::Win32::Storage::FileSystem::{
                    GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
                };
                let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
                if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } == 0
                    || info.nNumberOfLinks != 1
                    || info.dwFileAttributes & 0x410 != 0
                {
                    return Err(fail("原生入口文件身份不明确"));
                }
                (
                    info.dwVolumeSerialNumber as u64,
                    ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64,
                )
            };
            #[cfg(not(windows))]
            let (volume, index) = (0, 0);
            facts.insert(name.into(), (volume, index, sha));
            files.push(f);
        }
        Ok(Self {
            files,
            facts: EntryFacts {
                manifest_sha256: hash::sha256_hex(&raw),
                files: facts,
            },
            #[cfg(windows)]
            _parent: parent,
        })
    }
    fn check(&self, c: &Context) -> AppResult<()> {
        let _retained = &self.files;
        if Self::open(c)?.facts != self.facts {
            return Err(fail("原生入口在本次操作期间变化"));
        }
        Ok(())
    }
}
struct Admitted {
    program: Option<program_selection::SelectedProgram>,
    entry: EntryPin,
}
impl Admitted {
    fn check(&self, c: &Context) -> AppResult<()> {
        if let Some(p) = &self.program {
            program_selection::verify_current(&c.program_root, p)?;
        }
        self.entry.check(c)
    }
}
fn command(c: &Context) -> PathBuf {
    c.program_root.join("ocx.exe")
}
fn console(c: &Context) -> PathBuf {
    c.program_root.join("ocxd.exe")
}
fn directory(c: &Context) -> AppResult<String> {
    command(c)
        .parent()
        .and_then(Path::to_str)
        .map(str::to_owned)
        .ok_or_else(|| fail("命令目录无法表示为 PATH"))
}
/// Never-opened installation: observe absence without creating a data root,
/// registry key, lock or default binding. Existing/unknown objects refuse.
pub(super) fn pristine_installer(profile: &Path, program_root: &Path) -> AppResult<bool> {
    let anchor = profile.join(".codex-desktop/desktop");
    let legacy = program_root.join("runtime/bin/ocx.cmd");
    safety::check_path(profile, &anchor, true)?;
    safety::check_path(program_root, &legacy, true)?;
    let absent = |path: &Path| match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(io(e)),
        Ok(_) => Ok(false),
    };
    Ok(absent(&anchor)? && absent(&legacy)?)
}
trait Registry {
    fn read(&self) -> AppResult<Option<PathValue>>;
    fn replace(&self, before: &Option<PathValue>, after: &Option<PathValue>) -> AppResult<()>;
    fn notify(&self) -> AppResult<()>;
}
#[cfg(windows)]
struct Native;
#[cfg(windows)]
impl Registry for Native {
    fn read(&self) -> AppResult<Option<PathValue>> {
        crate::infrastructure::windows_cli024::read_user_path()
            .map(|v| {
                v.map(|v| PathValue {
                    value_type: v.value_type,
                    bytes: v.bytes,
                })
            })
            .map_err(|_| fail("无法核对当前用户 PATH"))
    }
    fn replace(&self, before: &Option<PathValue>, after: &Option<PathValue>) -> AppResult<()> {
        let native = |v: &Option<PathValue>| {
            v.as_ref()
                .map(|v| crate::infrastructure::windows_cli024::RegistryValue {
                    value_type: v.value_type,
                    bytes: v.bytes.clone(),
                })
        };
        crate::infrastructure::windows_cli024::replace_user_path(&native(before), &native(after))
            .map_err(|_| fail("PATH 写入或读回未确认，原操作保留；不会覆盖外部变化"))
    }
    fn notify(&self) -> AppResult<()> {
        crate::infrastructure::windows_cli024::notify_environment_changed()
            .map_err(|_| fail("环境通知未确认，请重新核对并继续原操作"))
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Installed {
    schema_version: u32,
    context: Context,
    path_edit: PathEdit,
    command_path: PathBuf,
    entry_kind: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Change {
    before: Option<Vec<u8>>,
    after: Option<Vec<u8>>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Transaction {
    schema_version: u32,
    context: Context,
    action: Action,
    entry: EntryFacts,
    path_before: Option<PathValue>,
    path_after: Option<PathValue>,
    record: Change,
}
fn private_read(root: &Path, path: &Path) -> AppResult<Option<Vec<u8>>> {
    safety::check_path(root, path, true)?;
    #[cfg(windows)]
    {
        use crate::infrastructure::windows_official_runtime024::PrivateRecord;
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io(e)),
            Ok(_) => {}
        }
        PrivateRecord::open(path, PRIVATE_MAX)
            .map_err(io)?
            .read()
            .map(Some)
            .map_err(io)
    }
    #[cfg(not(windows))]
    {
        read(root, path)
    }
}
fn validate_record(c: &Context, v: &Installed) -> AppResult<()> {
    if v.schema_version != SCHEMA
        || v.context != *c
        || v.command_path != command(c)
        || v.entry_kind != ENTRY_KIND
    {
        return Err(fail("Windows 终端登记不属于当前应用与配置目录"));
    }
    policy::validate(&v.path_edit, &directory(c)?)
}
fn installed(c: &Context) -> AppResult<Option<Installed>> {
    private_read(&c.desktop_root, &c.record())?
        .map(|raw| {
            let v: Installed = decode(&raw)?;
            validate_record(c, &v)?;
            Ok(v)
        })
        .transpose()
}
fn validate_transaction(c: &Context, t: &Transaction) -> AppResult<()> {
    if t.schema_version != SCHEMA || t.context != *c {
        return Err(fail("Windows 终端事务来源变化"));
    }
    for v in [&t.path_before, &t.path_after].into_iter().flatten() {
        v.text()?;
    }
    let before = t
        .record
        .before
        .as_deref()
        .map(decode::<Installed>)
        .transpose()?;
    let after = t
        .record
        .after
        .as_deref()
        .map(decode::<Installed>)
        .transpose()?;
    for r in before.iter().chain(after.iter()) {
        validate_record(c, r)?;
    }
    match t.action {
        Action::Enable => {
            let after = after.ok_or_else(|| fail("终端启用缺少后像"))?;
            if let Some(before) = before {
                if encode(&before)? != encode(&after)? || t.path_before != t.path_after {
                    return Err(fail("已登记入口不能被重新绑定"));
                }
            } else {
                let expected = policy::enable(&t.path_before, &directory(c)?)?;
                if expected != after.path_edit || expected.after != t.path_after {
                    return Err(fail("PATH 启用后像不能从原件重建"));
                }
            }
        }
        Action::Disable => {
            let before = before.ok_or_else(|| fail("终端停用缺少原登记"))?;
            if after.is_some()
                || policy::disable(&before.path_edit, &t.path_before, &directory(c)?)?
                    != t.path_after
            {
                return Err(fail("PATH 停用不是原登记的精确撤销"));
            }
        }
    }
    Ok(())
}
fn pending(c: &Context) -> AppResult<Option<Transaction>> {
    private_read(&c.desktop_root, &c.pending())?
        .map(|raw| {
            let t: Transaction = decode(&raw)?;
            validate_transaction(c, &t)?;
            Ok(t)
        })
        .transpose()
}
fn validate_context(c: &Context) -> AppResult<()> {
    c.validate()?;
    #[cfg(windows)]
    {
        use crate::infrastructure::windows_official_runtime024::PinnedDirectory;
        PinnedDirectory::open_private(&c.desktop_root)
            .map_err(io)?
            .recheck()
            .map_err(io)?;
        PinnedDirectory::open_private(&c.opencodex_home)
            .map_err(io)?
            .recheck()
            .map_err(io)?;
        if c.manager_executable != c.program_root.join("opencodex-desktop.exe") {
            return Err(fail("Desktop 入口位置未确认"));
        }
    }
    Ok(())
}
fn expand(text: &str, c: &Context) -> AppResult<String> {
    let (mut result, mut tail) = (String::new(), text);
    while let Some(at) = tail.find('%') {
        result.push_str(&tail[..at]);
        tail = &tail[at + 1..];
        let end = tail.find('%').ok_or_else(|| fail("PATH 环境变量不完整"))?;
        let name = &tail[..end];
        let value =
            if name.eq_ignore_ascii_case("USERPROFILE") || name.eq_ignore_ascii_case("HOME") {
                c.user_profile.to_str().map(str::to_owned)
            } else {
                std::env::vars_os().find_map(|(k, v)| {
                    k.to_str()
                        .filter(|k| k.eq_ignore_ascii_case(name))
                        .and_then(|_| v.into_string().ok())
                })
            }
            .ok_or_else(|| fail("PATH 环境变量无法确定"))?;
        if value.contains(['%', ';', '"']) || value.chars().any(char::is_control) {
            return Err(fail("PATH 环境变量展开不明确"));
        }
        result.push_str(&value);
        tail = &tail[end + 1..];
    }
    result.push_str(tail);
    Ok(result)
}
fn conflicts(
    c: &Context,
    current: &Option<PathValue>,
    search: &[PathBuf],
) -> AppResult<Vec<PathBuf>> {
    let mut paths = search.to_vec();
    if let Some(v) = current {
        let text = v.text()?;
        for part in policy::parts(&text)? {
            let part = policy::unquote(part)?;
            if part.is_empty() {
                continue;
            }
            let text = if v.value_type == 2 {
                expand(part, c)?
            } else {
                part.into()
            };
            let path = PathBuf::from(text);
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    let mut result = vec![];
    for dir in paths {
        if !dir.is_absolute() {
            return Err(fail("PATH 含相对目录，无法确定同名命令"));
        }
        for name in ["ocx", "ocx.com", "ocx.exe", "ocx.cmd", "ocx.bat", "ocx.ps1"] {
            let path = dir.join(name);
            if path == command(c) {
                continue;
            }
            match fs::symlink_metadata(&path) {
                Ok(_) => {
                    if !result.contains(&path) {
                        result.push(path)
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err(fail("无法核对 PATH 中的 ocx 命令")),
            }
        }
    }
    Ok(result)
}
fn check_current(c: &Context, t: &Transaction, r: &impl Registry) -> AppResult<()> {
    validate_context(c)?;
    let now = private_read(&c.desktop_root, &c.record())?;
    if now != t.record.before && now != t.record.after {
        return Err(fail("终端文件已被外部修改，原操作保留"));
    }
    let now = r.read()?;
    if now != t.path_before && now != t.path_after {
        return Err(fail("用户 PATH 已被外部修改，原操作保留"));
    }
    Ok(())
}
fn plan(
    c: &Context,
    action: Action,
    search: &[PathBuf],
    r: &impl Registry,
) -> AppResult<(Transaction, Preview, Option<Admitted>)> {
    validate_context(c)?;
    let entry = EntryPin::open(c)?;
    let current = r.read()?;
    let pending = pending(c)?;
    let is_pending = pending.is_some();
    let t = if let Some(t) = pending {
        if t.action != action {
            return Err(fail("请先继续原终端操作"));
        }
        t
    } else {
        let old = installed(c)?;
        let (path_after, record_after) = match action {
            Action::Enable => {
                let edit = match &old {
                    Some(v) => v.path_edit.clone(),
                    None => policy::enable(&current, &directory(c)?)?,
                };
                let after = if old.is_some() {
                    current.clone()
                } else {
                    edit.after.clone()
                };
                (
                    after,
                    Some(encode(&Installed {
                        schema_version: SCHEMA,
                        context: c.clone(),
                        path_edit: edit,
                        command_path: command(c),
                        entry_kind: ENTRY_KIND.into(),
                    })?),
                )
            }
            Action::Disable => {
                let old = old.ok_or_else(|| fail("尚未启用本应用终端入口"))?;
                (
                    policy::disable(&old.path_edit, &current, &directory(c)?)?,
                    None,
                )
            }
        };
        Transaction {
            schema_version: SCHEMA,
            context: c.clone(),
            action,
            entry: entry.facts.clone(),
            path_before: current.clone(),
            path_after,
            record: Change {
                before: private_read(&c.desktop_root, &c.record())?,
                after: record_after,
            },
        }
    };
    validate_transaction(c, &t)?;
    if t.entry != entry.facts {
        return Err(fail("原生入口与原事务来源不同，未继续"));
    }
    check_current(c, &t, r)?;
    let (mut version, mut selection) = (None, None);
    let mut admitted = Admitted {
        program: None,
        entry,
    };
    let found = if action == Action::Enable {
        let (target, platform) = program_layout::host_target()?;
        let selected = program_selection::read_complete(&c.program_root, platform, target)?
            .ok_or_else(|| fail("运行程序尚未就绪"))?;
        version = Some(selected.selection.version.clone());
        selection = Some(selected.selection.clone());
        admitted.program = Some(selected);
        conflicts(c, &current, search)?
    } else {
        vec![]
    };
    let observed = (private_read(&c.desktop_root, &c.record())?, r.read()?);
    check_current(c, &t, r)?;
    let digest = hash::sha256_hex(&encode(&(
        &t,
        &observed,
        &found,
        &selection,
        &admitted.entry.facts,
    ))?);
    let preview = Preview {
        action,
        enabled: t.record.before.is_some(),
        pending: is_pending,
        version,
        command_path: command(c),
        runtime_entry: console(c),
        opencodex_home: c.opencodex_home.clone(),
        profile_paths: vec![],
        conflicts: found,
        confirmation_digest: digest,
    };
    Ok((t, preview, Some(admitted)))
}
fn mutate(c: &Context, root: &Path, path: &Path, change: &Change) -> AppResult<()> {
    let now = private_read(root, path)?;
    if now == change.after {
        return Ok(());
    }
    if now != change.before {
        return Err(fail("终端文件在写入前变化，未覆盖"));
    }
    if let Some(after) = &change.after {
        atomic_write(path, after, 0o600)?;
    } else {
        fs::remove_file(path).map_err(io)?;
    }
    if private_read(root, path)? != change.after {
        return Err(fail("终端文件写后读回不符"));
    }
    safety::sync_directories(root, path.parent().unwrap())?;
    c.validate()
}
fn apply_with(
    c: &Context,
    action: Action,
    search: &[PathBuf],
    expected: &str,
    r: &impl Registry,
    point: &impl Fn(&str) -> AppResult<()>,
) -> AppResult<Outcome> {
    let lock = c.desktop_root.join("manager-state/terminal-cli");
    safety::check_path(
        &c.desktop_root,
        &crate::infrastructure::locking::lock_path_for(&lock),
        true,
    )?;
    let _lock = TargetFileLock::lock(&lock)?;
    let (t, p, admitted) = plan(c, action, search, r)?;
    if p.confirmation_digest != expected || !p.conflicts.is_empty() {
        return Err(fail("终端预览已变化或已有同名命令"));
    }
    let bytes = encode(&t)?;
    if bytes.len() > PRIVATE_MAX
        || [&t.record.after]
            .into_iter()
            .flatten()
            .any(|value| value.len() > PRIVATE_MAX)
    {
        return Err(fail("终端事务超过原生私有记录上限，未发布或修改 PATH"));
    }
    if !p.pending {
        let mut file = platform::create_new_private_file(&c.pending(), 0o600).map_err(io)?;
        file.write_all(&bytes).map_err(io)?;
        file.sync_all().map_err(io)?;
        safety::sync_directories(&c.desktop_root, c.pending().parent().unwrap())?;
    }
    let check = || {
        if let Some(source) = &admitted {
            source.check(c)?;
        }
        check_current(c, &t, r)?;
        if private_read(&c.desktop_root, &c.pending())?.as_deref() != Some(bytes.as_slice()) {
            return Err(fail("终端原事务在执行期间变化"));
        }
        Ok(())
    };
    let path = || -> AppResult<()> {
        let now = r.read()?;
        if now != t.path_after {
            r.replace(&t.path_before, &t.path_after)?;
        }
        Ok(())
    };
    check()?;
    point("pending")?;
    if action == Action::Disable {
        path()?;
        point("path")?;
        check()?;
    }
    // Installer-owned entry is observed only. Enable/disable never mutates it.
    point("command")?;
    check()?;
    if action == Action::Enable {
        path()?;
        point("path")?;
        check()?;
    }
    mutate(c, &c.desktop_root, &c.record(), &t.record)?;
    point("record")?;
    check()?;
    r.notify()?;
    point("notified")?;
    if let Some(source) = &admitted {
        if let Some(p) = &source.program {
            super::super::program_image::verify(p)?;
        }
    }
    point("image-readback")?;
    check()?;
    if private_read(&c.desktop_root, &c.record())? != t.record.after || r.read()? != t.path_after {
        return Err(fail("终端最终后像变化，原事务保留"));
    }
    fs::remove_file(c.pending()).map_err(io)?;
    safety::sync_directories(&c.desktop_root, c.pending().parent().unwrap())?;
    Ok(Outcome {
        action,
        enabled: action == Action::Enable,
        command_path: command(c),
        opencodex_home: c.opencodex_home.clone(),
    })
}
fn inspect_with(c: &Context, search: &[PathBuf], r: &impl Registry) -> AppResult<Preview> {
    let action = if let Some(t) = pending(c)? {
        t.action
    } else if installed(c)?.is_some() {
        Action::Disable
    } else {
        Action::Enable
    };
    plan(c, action, search, r).map(|(_, p, _)| p)
}
fn removal_with(c: &Context, search: &[PathBuf], r: &impl Registry) -> AppResult<Option<Preview>> {
    validate_context(c)?;
    if let Some(t) = pending(c)? {
        if t.action != Action::Disable {
            return Err(fail("请先完成原终端启用操作"));
        }
        return plan(c, Action::Disable, search, r).map(|(_, p, _)| Some(p));
    }
    if installed(c)?.is_some() {
        return plan(c, Action::Disable, search, r).map(|(_, p, _)| Some(p));
    }
    // The installer owns the always-present EXE; missing registration means no PATH ownership.
    if c.program_root.join("runtime/bin/ocx.cmd").exists() {
        return Err(fail("旧开发终端入口仍存在，请用原版本停用"));
    }
    Ok(None)
}
pub(super) fn require_forwarding(c: &Context) -> AppResult<EntryPin> {
    validate_context(c)?;
    let entry = EntryPin::open(c)?;
    if pending(c)?.is_some() || installed(c)?.is_none() {
        return Err(fail("终端入口尚未完成登记或已变化"));
    }
    entry.check(c)?;
    Ok(entry)
}
#[cfg(windows)]
pub(super) fn preview(c: &Context, a: Action, s: &[PathBuf]) -> AppResult<Preview> {
    plan(c, a, s, &Native).map(|(_, p, _)| p)
}
#[cfg(windows)]
pub(super) fn inspect(c: &Context, s: &[PathBuf]) -> AppResult<Preview> {
    inspect_with(c, s, &Native)
}
#[cfg(windows)]
pub(super) fn apply(c: &Context, a: Action, s: &[PathBuf], e: &str) -> AppResult<Outcome> {
    if crate::modules::test_sandbox::enabled() {
        return Err(fail("隔离模式不能更改当前 Windows 用户的 PATH"));
    }
    apply_with(c, a, s, e, &Native, &|_| Ok(()))
}
#[cfg(windows)]
pub(super) fn removal_preview(c: &Context, s: &[PathBuf]) -> AppResult<Option<Preview>> {
    removal_with(c, s, &Native)
}
#[cfg(windows)]
pub(super) fn revoke_for_removal(c: &Context, expected: Option<&str>) -> AppResult<()> {
    match removal_with(c, &[], &Native)? {
        Some(p) => {
            if Some(p.confirmation_digest.as_str()) != expected {
                return Err(fail("终端撤销预览变化"));
            }
            apply(c, Action::Disable, &[], &p.confirmation_digest).map(|_| ())
        }
        None if expected.is_none() => Ok(()),
        None => Err(fail("终端原登记已变化")),
    }
}
#[cfg(all(test, target_os = "macos", target_arch = "aarch64"))]
#[path = "terminal_cli_windows_tests.rs"]
mod tests;

#[cfg(all(test, windows))]
#[path = "terminal_cli_windows_native_tests.rs"]
mod native_tests;
