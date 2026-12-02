//! 托管安装内核（IMP `FZ-47` / `FZ-49` / `FZ-50`）。
//!
//! 一次安装要同时满足三件事：**能装上**、**装错不落地**、**凭据不泄漏**。
//! 因此顺序被固定为：
//!
//! 1. 目标前缀校验（`FZ-47` 写路径口径）→ `<前缀>.lock` 跨进程锁；
//! 2. 装进 `<前缀>.new-<随机>` 临时区（离线解包 / 联网走受控 npm）；
//! 3. 回读 `package.json` 校验 `name` / `version` / 入口可执行；
//! 4. 写 `.runtime-manifest.json`；
//! 5. **原子替换**前缀，再写稳定入口 `<数据根>/runtime/bin/ocx`。
//!
//! 任一步失败都会清理临时区并**保持现有前缀与运行来源不变**（`FZ-47`）。
//!
//! 本模块不读 PATH、不自行解析 `~/.npmrc`、不写系统代理；npm 自身仍按其规则读取用户配置。
//! 含凭据的代理只写临时 `--userconfig`（`0600`，用完即删）。

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::archive::{self, ArchiveRejection};
use super::paths::{self, PathRejection};
use super::{
    now_rfc3339, InstallHistoryEntry, MANAGED_ENTRY_RELATIVE, MANIFEST_FILENAME, OFFICIAL_PACKAGE,
};
use crate::errors::AppError;
use crate::infrastructure::atomic_write::atomic_write;
use crate::infrastructure::locking::TargetFileLock;

/// 包体在前缀内的落点（`node_modules/@bitkyc08/opencodex`）。
pub const PACKAGE_SUBPATH: &str = "node_modules/@bitkyc08/opencodex";

/// 私有项目 `package.json` 的文件名（前缀根）。
pub const PROJECT_PACKAGE_FILENAME: &str = "package.json";

/// 默认版本通道（`FZ-50`：版本默认 `latest`，可显式指定具体版本）。
pub fn default_version() -> &'static str {
    crate::modules::runtime_defaults::install_default_tag()
}

/// 空闲多久没有输出就提示「可能卡住」（`FZ-50`）。
pub fn idle_hint() -> Duration {
    crate::modules::runtime_defaults::install_idle_notice()
}

// ---------------------------------------------------------------------------
// 代理（`FZ-50`）
// ---------------------------------------------------------------------------

/// 代理协议。SOCKS5 一律用 `socks5h://`（让 DNS 也走代理，避免本地泄漏）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyScheme {
    Http,
    Socks5h,
}

impl ProxyScheme {
    pub fn as_str(self) -> &'static str {
        match self {
            ProxyScheme::Http => "http",
            ProxyScheme::Socks5h => "socks5h",
        }
    }

    /// 界面与 IPC 输入的解析；不接受其它协议。
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "http" => Some(ProxyScheme::Http),
            "socks5" | "socks5h" => Some(ProxyScheme::Socks5h),
            _ => None,
        }
    }
}

/// 代理凭据；**只进临时 `--userconfig`，绝不进 argv**（`FZ-50`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyCredential {
    pub username: String,
    pub secret: String,
}

/// 一次安装使用的代理配置；只在本次调用生效，不落盘。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyConfig {
    pub scheme: ProxyScheme,
    /// `host` 或 `host:port`。
    pub host: String,
    pub credential: Option<ProxyCredential>,
}

impl ProxyConfig {
    pub fn new(scheme: ProxyScheme, host: impl Into<String>) -> Self {
        Self {
            scheme,
            host: host.into(),
            credential: None,
        }
    }

    pub fn with_credential(
        mut self,
        username: impl Into<String>,
        secret: impl Into<String>,
    ) -> Self {
        self.credential = Some(ProxyCredential {
            username: username.into(),
            secret: secret.into(),
        });
        self
    }

    pub fn has_credential(&self) -> bool {
        self.credential.is_some()
    }

    /// 无凭据形式：`<scheme>://host[:port]`。
    pub fn url_without_credential(&self) -> String {
        format!("{}://{}", self.scheme.as_str(), self.host)
    }

    /// 界面与日志统一展示的掩码形式：`<scheme>://***@host[:port]`。
    pub fn masked(&self) -> String {
        format!("{}://***@{}", self.scheme.as_str(), self.host)
    }

    /// 写入临时 `--userconfig` 的含凭据形式；无凭据时返回 `None`。
    pub fn url_with_credential(&self) -> Option<String> {
        self.credential.as_ref().map(|credential| {
            format!(
                "{}://{}:{}@{}",
                self.scheme.as_str(),
                credential.username,
                credential.secret,
                self.host
            )
        })
    }

    /// 校验：协议已固定，地址必须非空且不含空白与 `@`（避免把凭据顺手写进地址）。
    pub fn validate(&self) -> Result<(), InstallError> {
        let host = self.host.trim();
        if host.is_empty() {
            return Err(InstallError::BadProxy {
                reason: "代理地址不能为空".to_string(),
            });
        }
        if host.contains(['@', ' ', '\t', '\n']) {
            return Err(InstallError::BadProxy {
                reason: "代理地址不能包含空白或 `@`；凭据请单独填写".to_string(),
            });
        }
        Ok(())
    }
}

/// 把 URL 里的凭据替换成 `***`（npm 输出落日志前的兜底掩码）。
pub fn strip_url_credentials(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = String::with_capacity(input.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if input[index..].starts_with("://") {
            output.push_str("://");
            index += 3;
            let start = index;
            let mut end = index;
            while end < bytes.len()
                && !matches!(
                    bytes[end],
                    b'/' | b' ' | b'\t' | b'\n' | b'\r' | b'"' | b'\'' | b','
                )
            {
                end += 1;
            }
            let authority = &input[start..end];
            match authority.rfind('@') {
                Some(at) => {
                    output.push_str("***");
                    output.push_str(&authority[at..]);
                }
                None => output.push_str(authority),
            }
            index = end;
        } else {
            let ch = input[index..].chars().next().unwrap_or('\u{fffd}');
            output.push(ch);
            index += ch.len_utf8();
        }
    }
    output
}

/// 日志与界面共用的掩码器：先做通用 URL 凭据替换，再逐字抹掉已知秘密。
#[derive(Debug, Clone, Default)]
pub struct Masker {
    secrets: Vec<String>,
}

impl Masker {
    pub fn new(secrets: Vec<String>) -> Self {
        Self {
            secrets: secrets
                .into_iter()
                .filter(|secret| !secret.is_empty())
                .collect(),
        }
    }

    pub fn apply(&self, line: &str) -> String {
        let mut masked = strip_url_credentials(line);
        for secret in &self.secrets {
            if masked.contains(secret.as_str()) {
                masked = masked.replace(secret.as_str(), "***");
            }
        }
        masked
    }
}

// ---------------------------------------------------------------------------
// 进度事件（B3 的载荷类型；事件推送接线在命令层）
// ---------------------------------------------------------------------------

/// 安装阶段；界面按它决定进度条文案与是否显示命令行明细。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallPhase {
    /// 校验安装位置与并发行。
    Preparing,
    /// 联网：向 registry 取包（npm pack）。
    Downloading,
    /// 联网：装进私有前缀（npm install）。
    Installing,
    /// 离线：校验离线包。
    Validating,
    /// 离线：展开到私有前缀。
    Extracting,
    /// 回读校验入口与版本。
    Verifying,
    /// 原子替换前缀并写入口。
    Activating,
    /// 终态成功。
    Done,
    /// 终态失败（会回滚，不改现有来源）。
    Failed,
}

impl InstallPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            InstallPhase::Preparing => "preparing",
            InstallPhase::Downloading => "downloading",
            InstallPhase::Installing => "installing",
            InstallPhase::Validating => "validating",
            InstallPhase::Extracting => "extracting",
            InstallPhase::Verifying => "verifying",
            InstallPhase::Activating => "activating",
            InstallPhase::Done => "done",
            InstallPhase::Failed => "failed",
        }
    }

    /// 是否属于「联网安装的命令行明细」阶段（`UI规范` §18.2）。
    pub fn shows_command_lines(self) -> bool {
        matches!(self, InstallPhase::Downloading | InstallPhase::Installing)
    }
}

/// 一条进度事件（`FZ-48`：**不落盘**，只在运行期推送）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct InstallProgress {
    pub phase: InstallPhase,
    pub percent: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
}

/// 进度出口；命令层实现它并把事件转发成 Tauri 事件。
pub trait InstallProgressSink: Send + Sync {
    fn emit(&self, progress: InstallProgress);
}

/// 什么都不做的出口（非交互安装使用）。
pub struct NullProgressSink;

impl InstallProgressSink for NullProgressSink {
    fn emit(&self, _progress: InstallProgress) {}
}

/// 收集进度到内存，供测试断言阶段顺序与掩码效果。
#[derive(Debug, Default)]
pub struct RecordingProgressSink {
    events: std::sync::Mutex<Vec<InstallProgress>>,
}

impl RecordingProgressSink {
    pub fn events(&self) -> Vec<InstallProgress> {
        self.events
            .lock()
            .map(|events| events.clone())
            .unwrap_or_default()
    }

    pub fn lines(&self) -> Vec<String> {
        self.events()
            .into_iter()
            .filter_map(|event| event.line)
            .collect()
    }
}

impl InstallProgressSink for RecordingProgressSink {
    fn emit(&self, progress: InstallProgress) {
        if let Ok(mut events) = self.events.lock() {
            events.push(progress);
        }
    }
}

// ---------------------------------------------------------------------------
// 取消
// ---------------------------------------------------------------------------

/// 跨线程的取消标志；`FZ-50` 要求取消后终止子进程并清理临时前缀。
#[derive(Debug, Clone, Default)]
pub struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub(crate) fn same_operation(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

// ---------------------------------------------------------------------------
// 落地清单（`FZ-47`）
// ---------------------------------------------------------------------------

/// 安装源种类（清单里的 `source` 字段）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallSourceKind {
    Registry,
    Offline,
}

impl InstallSourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            InstallSourceKind::Registry => "registry",
            InstallSourceKind::Offline => "offline",
        }
    }
}

/// `<前缀>/.runtime-manifest.json`；一级卸载的判定依据（`FZ-51`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct RuntimeManifest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activation: Option<super::protection::ActivationProof>,
    pub package: String,
    pub version: String,
    pub tarball_sha256: String,
    pub installed_at: String,
    pub npm_path: String,
    pub scripts_enabled: bool,
    pub source: InstallSourceKind,
}

// ---------------------------------------------------------------------------
// 输入 / 输出
// ---------------------------------------------------------------------------

/// 安装源。
#[derive(Debug, Clone)]
pub enum InstallSource {
    /// 联网安装官方包；`version` 为 `latest` 或具体 semver。
    Registry {
        version: String,
        proxy: Option<ProxyConfig>,
    },
    /// 离线导入一个已下载的 `.tgz`。
    Offline { archive: PathBuf },
}

/// 一次安装请求；`prefix` 由命令层解析并做过初筛，这里仍会**再校验一次**。
#[derive(Debug, Clone)]
pub struct InstallRequest {
    pub prefix: PathBuf,
    pub source: InstallSource,
    /// 用户是否已在二次确认框里显式允许执行安装脚本（`FZ-50`）。
    pub allow_scripts: bool,
    /// 已发现的 npm 绝对路径；联网安装必需。
    pub npm_path: Option<PathBuf>,
    /// 已发现的 node 绝对路径；用于生成入口启动器。
    pub node_path: Option<PathBuf>,
}

#[path = "install_versioned.rs"]
pub mod versioned;

/// 一次成功安装的事实。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallOutcome {
    pub package: String,
    pub version: String,
    pub target: PathBuf,
    pub entry: PathBuf,
    pub tarball_sha256: String,
    pub source: InstallSourceKind,
    pub scripts_enabled: bool,
    pub npm_path: String,
    pub installed_at: String,
    pub proxy_used: bool,
}

impl InstallOutcome {
    /// 代理进程正在运行时，新来源要等重启才生效（`FZ-48`）。
    pub fn restart_required(&self, proxy_running: bool) -> bool {
        proxy_running
    }

    pub fn history_entry(&self, result: &str, reason: Option<String>) -> InstallHistoryEntry {
        InstallHistoryEntry {
            action: "install".to_string(),
            result: result.to_string(),
            package: self.package.clone(),
            version: self.version.clone(),
            target: self.target.to_string_lossy().into_owned(),
            at: now_rfc3339(),
            reason,
        }
    }
}

// ---------------------------------------------------------------------------
// 错误
// ---------------------------------------------------------------------------

/// 安装失败的稳定分类；`code()` 是界面与日志共用的标识。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallError {
    /// 目标前缀被写路径校验拒绝。
    Target(PathRejection),
    /// 前缀被其它写者占用。
    Locked,
    /// 联网安装但找不到 npm。
    NpmMissing,
    /// 代理参数不合法。
    BadProxy { reason: String },
    /// 离线包不合规。
    Archive(ArchiveRejection),
    /// npm 以非零退出码结束。
    NpmFailed { exit_code: i32, detail: String },
    /// 包内 `name` 与官方包不一致。
    PackageNameMismatch { found: String },
    /// 包内 `version` 与预期不一致。
    VersionMismatch { expected: String, found: String },
    /// 入口缺失 / 不可执行，且用户未允许执行安装脚本。
    ScriptsRequired,
    /// 用户取消。
    Cancelled,
    /// Stable v2 admission/recovery reason exposed through AppError.
    Recovery { code: &'static str, detail: String },
    /// 其它文件系统失败。
    FileSystem { operation: String, detail: String },
}

impl InstallError {
    pub fn code(&self) -> &'static str {
        match self {
            InstallError::Target(rejection) => rejection.code(),
            InstallError::Locked => "prefix_locked",
            InstallError::NpmMissing => "npm_missing",
            InstallError::BadProxy { .. } => "bad_proxy",
            InstallError::Archive(rejection) => rejection.code(),
            InstallError::NpmFailed { .. } => "npm_failed",
            InstallError::PackageNameMismatch { .. } => "package_name_mismatch",
            InstallError::VersionMismatch { .. } => "version_mismatch",
            InstallError::ScriptsRequired => "scripts_required",
            InstallError::Cancelled => "cancelled",
            InstallError::Recovery { code, .. } => code,
            InstallError::FileSystem { .. } => "filesystem",
        }
    }

    /// 用户可读的一句话；界面在此基础上补出口（如「去允许安装脚本」）。
    pub fn message(&self) -> String {
        match self {
            InstallError::Target(rejection) => match rejection {
                PathRejection::NotAbsolute => "安装位置必须是绝对路径".to_string(),
                PathRejection::Missing => "安装位置的父目录不存在".to_string(),
                PathRejection::NotRegularFile => "安装位置不是普通目录".to_string(),
                PathRejection::NotExecutable => "安装位置不可执行".to_string(),
                PathRejection::SymlinkComponent => "安装位置包含符号链接，已拒绝".to_string(),
                PathRejection::SystemProtected => "安装位置落在系统保护目录内，已拒绝".to_string(),
                PathRejection::NotDirectory => "安装位置不是目录".to_string(),
                PathRejection::NotWritable => "安装位置不可写".to_string(),
            },
            InstallError::Locked => "安装位置正被其它操作占用，请稍后重试".to_string(),
            InstallError::NpmMissing => "未发现可用的 npm；联网安装需要本机 npm".to_string(),
            InstallError::BadProxy { reason } => format!("代理设置不合法：{reason}"),
            InstallError::Archive(rejection) => {
                format!("离线包校验未通过：{}", rejection.code())
            }
            InstallError::NpmFailed { exit_code, detail } => {
                format!("npm 命令失败（退出码 {exit_code}）：{detail}")
            }
            InstallError::PackageNameMismatch { found } => {
                format!("包名不是官方包 {OFFICIAL_PACKAGE}（实际 {found}）")
            }
            InstallError::VersionMismatch { expected, found } => {
                format!("版本不一致：期望 {expected}，实际 {found}")
            }
            InstallError::ScriptsRequired => {
                "该包需要执行安装脚本才能生成入口；需要你的二次确认".to_string()
            }
            InstallError::Cancelled => "安装已取消".to_string(),
            InstallError::Recovery { detail, .. } => detail.clone(),
            InstallError::FileSystem { operation, detail } => {
                format!("文件操作失败（{operation}）：{detail}")
            }
        }
    }
}

impl From<PathRejection> for InstallError {
    fn from(value: PathRejection) -> Self {
        InstallError::Target(value)
    }
}

impl From<ArchiveRejection> for InstallError {
    fn from(value: ArchiveRejection) -> Self {
        InstallError::Archive(value)
    }
}

impl From<AppError> for InstallError {
    fn from(value: AppError) -> Self {
        match value {
            AppError::TargetLockTimeout { .. } => InstallError::Locked,
            other => InstallError::FileSystem {
                operation: "runtime install".to_string(),
                detail: other.to_string(),
            },
        }
    }
}

impl From<InstallError> for AppError {
    fn from(value: InstallError) -> Self {
        AppError::RuntimeManaged {
            code: value.code().to_string(),
            detail: value.message(),
        }
    }
}

// ---------------------------------------------------------------------------
// npm 调用边界
// ---------------------------------------------------------------------------

/// `npm pack` 的输入。
#[derive(Debug, Clone)]
pub struct NpmPackRequest {
    pub npm_path: PathBuf,
    pub node_dir: Option<PathBuf>,
    pub version: String,
    pub proxy: Option<ProxyConfig>,
    /// 下载物的落地目录（临时区）。
    pub work_dir: PathBuf,
}

/// `npm install --prefix <prefix> @bitkyc08/opencodex@<version>` 的输入。
#[derive(Debug, Clone)]
pub struct NpmInstallRequest {
    pub npm_path: PathBuf,
    pub node_dir: Option<PathBuf>,
    pub prefix: PathBuf,
    /// Registry version/tag, or the absolute validated tarball when offline.
    pub version: String,
    pub proxy: Option<ProxyConfig>,
    /// 为真时**不**传 `--ignore-scripts`（会执行包内代码）。
    pub scripts_enabled: bool,
    /// 为真时传 `--offline`：离线导入只用 npm 缓存解析依赖，绝不联网（`FZ-49`）。
    pub offline: bool,
}

/// npm 的观测输出。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpmOutcome {
    pub exit_code: i32,
}

/// npm 调用边界；测试用假实现替换，生产用 [`SystemNpmRunner`]。
pub trait NpmRunner: Send + Sync {
    fn configured_proxy(&self) -> bool {
        false
    }
    fn pack(
        &self,
        request: &NpmPackRequest,
        sink: &dyn InstallProgressSink,
        cancel: &CancelFlag,
    ) -> Result<PathBuf, InstallError>;

    fn install_package(
        &self,
        request: &NpmInstallRequest,
        sink: &dyn InstallProgressSink,
        cancel: &CancelFlag,
    ) -> Result<NpmOutcome, InstallError>;
}

/// 入口版本探针：装上之后**真的跑一次**入口读版本（`FZ-47` 的「版本可读」）。
///
/// 这一步不能省：官方包的口子入口在归档里是存在的，但它依赖 `bun` 等依赖
/// （由安装脚本 / 依赖安装准备）。只检查「文件存在且可执行」会把一个装上就跑不起来的
/// 前缀判成成功——安装脚本边界也就永远不会被触发。
pub trait VersionProbe: Send + Sync {
    /// 运行入口一次读取版本；读不到返回 `None`。
    fn probe(&self, node: Option<&Path>, script: &Path) -> Option<String>;
}

/// 真实探针：用绝对 node（有则用）跑 `<入口> --version`，带超时。
#[derive(Debug, Clone)]
pub struct RealVersionProbe {
    pub timeout: Duration,
}

impl Default for RealVersionProbe {
    fn default() -> Self {
        Self {
            timeout: crate::modules::runtime_defaults::install_probe_timeout(),
        }
    }
}

impl VersionProbe for RealVersionProbe {
    fn probe(&self, node: Option<&Path>, script: &Path) -> Option<String> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .ok()?;
        runtime.block_on(async {
            use tokio::io::AsyncReadExt;
            let mut command = match node {
                Some(node) => {
                    let mut c = tokio::process::Command::new(node);
                    c.arg(script);
                    c
                }
                None => tokio::process::Command::new(script),
            };
            command.env_clear();
            let home = crate::infrastructure::platform::home_dir();
            crate::infrastructure::platform::apply_user_environment(
                command.as_std_mut(),
                home.as_ref().map(|p| p.as_os_str()),
            );
            command.env(
                "PATH",
                crate::infrastructure::platform::controlled_path(
                    node.and_then(Path::parent).map(Path::to_path_buf),
                    None,
                ),
            );
            command
                .arg("--version")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .kill_on_drop(true);
            #[cfg(unix)]
            {
                command.process_group(0);
            }
            #[cfg(windows)]
            let job =
                crate::infrastructure::windows_query_job::OwnedQueryJob::new(&mut command).ok()?;
            let mut child = command.spawn().ok()?;
            #[cfg(windows)]
            if job.assign_and_resume(&child).is_err() {
                let _ = child.kill().await;
                return None;
            }
            #[cfg(unix)]
            let pid = child.id();
            let mut stdout = child.stdout.take()?.take(64 * 1024 + 1);
            let mut output = Vec::new();
            // One deadline covers root exit, bounded output and inherited pipes.
            let observed = tokio::time::timeout(self.timeout, async {
                let (status, read) =
                    tokio::try_join!(child.wait(), stdout.read_to_end(&mut output))?;
                let _ = read;
                Ok::<_, std::io::Error>(status)
            })
            .await;
            #[cfg(windows)]
            let family_exited = job.terminate_and_wait().await.is_ok();
            #[cfg(unix)]
            if let Some(pid) = pid {
                unsafe {
                    libc::kill(-(pid as i32), libc::SIGKILL);
                }
            }
            let _ = child.kill().await;
            let _ = child.wait().await;
            #[cfg(windows)]
            if !family_exited {
                return None;
            }
            let status = observed.ok()?.ok()?;
            if !status.success() || output.len() > 64 * 1024 {
                return None;
            }
            extract_semver(&String::from_utf8_lossy(&output))
        })
    }
}

#[cfg(all(test, windows))]
mod windows_launcher_tests {
    use super::*;

    #[test]
    fn generated_launcher_executes_exact_node_and_script_with_literal_special_paths() {
        let root = tempfile::Builder::new()
            .prefix("ocx 中文 space & %literal% ! ")
            .tempdir()
            .unwrap();
        let node = std::env::var_os("OPENCODEX_TEST_NODE")
            .map(PathBuf::from)
            .expect("OPENCODEX_TEST_NODE must name the absolute test Node");
        let script = root.path().join("script 中文 %name%.js");
        std::fs::write(
            &script,
            "console.log(JSON.stringify(process.argv.slice(2)));",
        )
        .unwrap();
        let entry = root.path().join("ocx.cmd");
        write_entry(&entry, Some(&node), &script).unwrap();
        let output = Command::new(&entry)
            .args(["status", "--json"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let args: Vec<String> = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(args, ["status", "--json"]);
        assert!(std::fs::read_to_string(entry)
            .unwrap()
            .contains("DisableDelayedExpansion"));
    }
}

/// 固定回复的探针（测试用），避免单测真的起子进程。
#[derive(Debug, Clone, Default)]
pub struct FixedVersionProbe {
    pub version: Option<String>,
}

impl VersionProbe for FixedVersionProbe {
    fn probe(&self, _node: Option<&Path>, _script: &Path) -> Option<String> {
        self.version.clone()
    }
}

/// Read a complete SemVer token. Never truncate a prerelease/build suffix: the
/// verified package manifest must equal the executable's actual version.
pub fn extract_semver(text: &str) -> Option<String> {
    static VERSION: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(concat!(
            r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)",
            r"(?:-(?:0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)",
            r"(?:\.(?:0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*))*)?",
            r"(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$",
        ))
        .expect("constant SemVer token pattern")
    });
    text.split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | '[' | ']' | ',' | ';'))
        .map(|token| token.strip_prefix('v').unwrap_or(token))
        .find(|token| VERSION.is_match(token))
        .map(str::to_owned)
}

/// 真实 npm 适配器：受控环境 + 可选代理 + 临时 `--userconfig`。
#[derive(Debug)]
pub struct SystemNpmRunner {
    /// 真实用户 HOME；缓存目录独立指定，不通过替换 HOME 重定向。
    pub home: Option<PathBuf>,
    cache: PathBuf,
    network: crate::modules::network_defaults::npm_proxy::Snapshot,
}

impl SystemNpmRunner {
    pub fn new(home: Option<PathBuf>, cache: PathBuf) -> Self {
        Self {
            home,
            cache,
            network: Default::default(),
        }
    }

    /// Captured at the command boundary; never inherits the process's proxy
    /// environment or writes npm/global/user configuration.
    pub fn with_no_proxy(mut self, no_proxy: String) -> Self {
        self.network = self.network.with_bypass(no_proxy);
        self
    }
    pub fn with_network(
        self,
        policy: crate::modules::preferences::ProxyPolicy,
        bypass: String,
    ) -> crate::errors::AppResult<Self> {
        Ok(self.with_network_snapshot(
            crate::modules::network_defaults::npm_proxy::Snapshot::capture(policy, bypass)?,
        ))
    }
    pub(crate) fn with_network_snapshot(
        mut self,
        snapshot: crate::modules::network_defaults::npm_proxy::Snapshot,
    ) -> Self {
        self.network = snapshot;
        self
    }

    fn log_directory(&self) -> PathBuf {
        self.cache
            .parent()
            .and_then(Path::parent)
            .unwrap_or(&self.cache)
            .join("logs/runtime-install")
    }

    /// 受控命令：清空继承环境，只给 node / npm 目录与系统最小 PATH；
    /// **不注入应用持有的任何凭据环境变量**，也不继承 `npm_config_*`（`FZ-50`）。
    fn base_command(&self, npm_path: &Path, node_dir: Option<&Path>) -> Command {
        let mut command = if npm_path
            .file_name()
            .is_some_and(|name| name == "npm-cli.js")
        {
            // A bundled npm CLI is JavaScript, including on Windows. Invoke it
            // with the explicitly injected Node, never its env-node shebang.
            let node = node_dir
                .map(|dir| dir.join(if cfg!(windows) { "node.exe" } else { "node" }))
                .unwrap_or_else(|| PathBuf::from("/__missing_explicit_node__/node"));
            let mut command = Command::new(node);
            command.arg(dunce::simplified(npm_path));
            command
        } else {
            Command::new(dunce::simplified(npm_path))
        };
        command.env_clear();
        let directories = node_dir
            .into_iter()
            .chain(npm_path.parent())
            .map(|path| dunce::simplified(path).to_path_buf());
        let path = crate::infrastructure::platform::controlled_path(directories, None);
        command.env("PATH", path);
        command.env("LANG", "C.UTF-8");
        command.env("LC_ALL", "C.UTF-8");
        command.env("npm_config_update_notifier", "false");
        self.network.apply(&mut command);
        command.env("npm_config_fund", "false");
        command.env("npm_config_audit", "false");
        command.env("npm_config_progress", "false");
        crate::infrastructure::platform::apply_user_environment(
            &mut command,
            self.home.as_ref().map(|home| home.as_os_str()),
        );
        command.env("npm_config_cache", dunce::simplified(&self.cache));
        command
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null());
        command
    }

    /// 代理相关参数；含凭据时改写临时 `--userconfig`（`0600`），凭据不进 argv。
    fn proxy_arguments(
        &self,
        proxy: &ProxyConfig,
        work_dir: &Path,
    ) -> Result<(Vec<std::ffi::OsString>, Option<TempUserconfig>), InstallError> {
        if !proxy.has_credential() {
            return Ok((
                vec![
                    std::ffi::OsString::from("--proxy"),
                    std::ffi::OsString::from(proxy.url_without_credential()),
                    std::ffi::OsString::from("--https-proxy"),
                    std::ffi::OsString::from(proxy.url_without_credential()),
                ],
                None,
            ));
        }
        let userconfig = TempUserconfig::create(work_dir, proxy)?;
        Ok((
            vec![
                std::ffi::OsString::from("--userconfig"),
                dunce::simplified(userconfig.path())
                    .as_os_str()
                    .to_os_string(),
            ],
            Some(userconfig),
        ))
    }
}

impl NpmRunner for SystemNpmRunner {
    fn configured_proxy(&self) -> bool {
        self.network.configured_proxy()
    }
    fn pack(
        &self,
        request: &NpmPackRequest,
        sink: &dyn InstallProgressSink,
        cancel: &CancelFlag,
    ) -> Result<PathBuf, InstallError> {
        std::fs::create_dir_all(&request.work_dir).map_err(|error| InstallError::FileSystem {
            operation: "create npm download directory".to_string(),
            detail: error.to_string(),
        })?;
        let (proxy_args, _userconfig) = match request.proxy.as_ref() {
            Some(proxy) => self.proxy_arguments(proxy, &request.work_dir)?,
            None => (Vec::new(), None),
        };
        let masker = masker_for(request.proxy.as_ref());
        let spec = format!("{OFFICIAL_PACKAGE}@{}", request.version);

        let mut command = self.base_command(&request.npm_path, request.node_dir.as_deref());
        if request.proxy.is_some() {
            for key in [
                "npm_config_proxy",
                "npm_config_https_proxy",
                "HTTP_PROXY",
                "HTTPS_PROXY",
            ] {
                command.env_remove(key);
            }
        }
        command
            .current_dir(dunce::simplified(&request.work_dir))
            .arg("pack")
            .arg(&spec)
            .arg("--pack-destination")
            .arg(dunce::simplified(&request.work_dir))
            .arg("--loglevel")
            .arg("info");
        command.args(&proxy_args);

        let (exit_code, tail, log_path) = run_streaming(
            command,
            sink,
            cancel,
            InstallPhase::Downloading,
            (5, 20),
            &masker,
            &self.log_directory(),
        )?;
        if exit_code != 0 {
            return Err(InstallError::NpmFailed {
                exit_code,
                detail: format!(
                    "npm pack：{}；日志：{}",
                    npm_reason(&tail, "未收到错误输出"),
                    log_path.display()
                ),
            });
        }
        newest_tarball(&request.work_dir).ok_or_else(|| InstallError::NpmFailed {
            exit_code,
            detail: format!("npm pack 没有产出 tarball；日志：{}", log_path.display()),
        })
    }

    fn install_package(
        &self,
        request: &NpmInstallRequest,
        sink: &dyn InstallProgressSink,
        cancel: &CancelFlag,
    ) -> Result<NpmOutcome, InstallError> {
        std::fs::create_dir_all(&request.prefix).map_err(|error| InstallError::FileSystem {
            operation: "create install prefix".to_string(),
            detail: error.to_string(),
        })?;
        let (proxy_args, _userconfig) = match request.proxy.as_ref() {
            Some(proxy) => self.proxy_arguments(proxy, &request.prefix)?,
            None => (Vec::new(), None),
        };
        let masker = masker_for(request.proxy.as_ref());
        let local_spec = request
            .version
            .strip_prefix("file:sources/")
            .filter(|name| {
                !name.is_empty() && !name.contains(['/', '\\', ':']) && name.ends_with(".tgz")
            });
        let spec = if local_spec.is_some() {
            std::ffi::OsString::from(&request.version)
        } else if Path::new(&request.version).is_absolute() {
            // A validated local tarball is an npm source in its own right.
            // Prefixing it with the registry package name produces an invalid
            // extended Windows path and fails with ENOENT.
            dunce::simplified(Path::new(&request.version))
                .as_os_str()
                .to_os_string()
        } else {
            std::ffi::OsString::from(format!("{OFFICIAL_PACKAGE}@{}", request.version))
        };

        let mut command = self.base_command(&request.npm_path, request.node_dir.as_deref());
        if request.proxy.is_some() {
            for key in [
                "npm_config_proxy",
                "npm_config_https_proxy",
                "HTTP_PROXY",
                "HTTPS_PROXY",
            ] {
                command.env_remove(key);
            }
        }
        command
            .current_dir(dunce::simplified(&request.prefix))
            .arg("install")
            .arg("--prefix")
            .arg(dunce::simplified(&request.prefix))
            .arg("--no-audit")
            .arg("--no-fund")
            .arg("--loglevel")
            .arg("info");
        if !request.scripts_enabled {
            command.arg("--ignore-scripts");
        }
        if request.offline {
            // 离线导入只用缓存解析依赖，绝不联网（`FZ-49`：离线包不联网）。
            command.arg("--offline");
        }
        command.args(&proxy_args);
        command.arg(&spec);

        let (exit_code, tail, log_path) = run_streaming(
            command,
            sink,
            cancel,
            InstallPhase::Installing,
            (45, 40),
            &masker,
            &self.log_directory(),
        )?;
        if exit_code != 0 {
            return Err(InstallError::NpmFailed {
                exit_code,
                detail: format!(
                    "npm install：{}；日志：{}",
                    npm_reason(&tail, "未收到错误输出"),
                    log_path.display()
                ),
            });
        }
        Ok(NpmOutcome { exit_code })
    }
}

/// 把 npm 末尾输出压成一句可读原因（已掩码）；全空时回落到兜底文案。
fn npm_reason(tail: &[String], fallback: &str) -> String {
    let is_error = |line: &&String| {
        let trimmed = line.trim();
        trimmed.contains("npm error") || trimmed.contains("npm ERR")
    };
    // 优先给出 `npm error code XXX`（最可操作），否则任一错误行，最后才用末尾行兜底。
    if let Some(line) = tail
        .iter()
        .find(|line| line.trim().contains("npm error code"))
    {
        return line.trim().chars().take(300).collect();
    }
    if let Some(line) = tail.iter().find(is_error) {
        return line.trim().chars().take(300).collect();
    }
    tail.last()
        .map(|line| line.trim().chars().take(300).collect::<String>())
        .filter(|line| !line.is_empty())
        .unwrap_or_else(|| fallback.to_string())
}

fn masker_for(proxy: Option<&ProxyConfig>) -> Masker {
    match proxy {
        Some(proxy) => Masker::new(
            proxy
                .credential
                .as_ref()
                .map(|credential| vec![credential.secret.clone()])
                .unwrap_or_default(),
        ),
        None => Masker::new(Vec::new()),
    }
}

/// 临时 `--userconfig`：Unix `0600`，内容只含 `proxy` / `https-proxy` 两行；
/// **Drop 即删**，成功、失败与取消都走同一条清理路径（`FZ-50`）。
#[derive(Debug)]
struct TempUserconfig {
    path: PathBuf,
}

impl TempUserconfig {
    fn create(directory: &Path, proxy: &ProxyConfig) -> Result<Self, InstallError> {
        let url = proxy.url_with_credential().ok_or(InstallError::BadProxy {
            reason: "缺少代理凭据".to_string(),
        })?;
        std::fs::create_dir_all(directory).map_err(|error| InstallError::FileSystem {
            operation: "create proxy config directory".to_string(),
            detail: error.to_string(),
        })?;
        let path = directory.join(format!(".npmrc-proxy-{}", random_suffix()));
        let content = format!("proxy={url}\nhttps-proxy={url}\n");
        atomic_write(&path, content.as_bytes(), 0o600).map_err(InstallError::from)?;
        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempUserconfig {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// 跑一条子进程命令，逐行推送输出（已掩码），并按需响应取消与空闲提示。
///
/// 返回退出码、脱敏末尾输出和完整命令日志位置；进度仍只在运行期推送。
fn run_streaming(
    mut command: Command,
    sink: &dyn InstallProgressSink,
    cancel: &CancelFlag,
    phase: InstallPhase,
    progress_range: (u8, u8),
    masker: &Masker,
    log_directory: &Path,
) -> Result<(i32, Vec<String>, PathBuf), InstallError> {
    use crate::infrastructure::platform::OpenOptionsModeExt;
    let (base_percent, span) = progress_range;
    let log_error = |error: std::io::Error| InstallError::FileSystem {
        operation: "write npm command log".into(),
        detail: error.to_string(),
    };
    std::fs::create_dir_all(log_directory).map_err(log_error)?;
    let log_path = log_directory.join(format!("npm-{}-{}.log", phase.as_str(), random_suffix()));
    let mut log = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .create_mode(0o600)
        .open(&log_path)
        .map_err(log_error)?;
    let invocation = serde_json::json!({
        "startedAt": now_rfc3339(),
        "program": command.get_program().to_string_lossy(),
        "arguments": command.get_args().map(|a| a.to_string_lossy()).collect::<Vec<_>>(),
        "workingDirectory": command.get_current_dir().map(|p| p.to_string_lossy()),
        // base_command clears inheritance; these are precisely the allowed variables.
        "environment": command.get_envs().map(|(k, v)| (k.to_string_lossy(), v.map(|v| v.to_string_lossy()))).collect::<std::collections::BTreeMap<_, _>>(),
    });
    writeln!(log, "{}", masker.apply(&invocation.to_string())).map_err(log_error)?;
    log.flush().map_err(log_error)?;
    sink.emit(InstallProgress {
        phase,
        percent: base_percent,
        line: Some(masker.apply(&format!(
            "命令：{} {:?}\n工作目录：{}\n日志：{}",
            command.get_program().to_string_lossy(),
            command.get_args().collect::<Vec<_>>(),
            command.get_current_dir().unwrap_or(Path::new("")).display(),
            log_path.display(),
        ))),
    });
    let mut child = command.spawn().map_err(|error| InstallError::FileSystem {
        operation: "spawn npm".to_string(),
        detail: {
            let _ = writeln!(log, "spawn failed: {error}");
            format!("{error}；日志：{}", log_path.display())
        },
    })?;
    let (sender, receiver) = std::sync::mpsc::channel::<(&'static str, String)>();
    if let Some(stdout) = child.stdout.take() {
        spawn_line_reader(stdout, "stdout", sender.clone());
    }
    if let Some(stderr) = child.stderr.take() {
        spawn_line_reader(stderr, "stderr", sender.clone());
    }
    drop(sender);

    let mut seen = 0u32;
    let mut tail: Vec<String> = Vec::new();
    let mut last_output = Instant::now();
    loop {
        if cancel.is_cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            let _ = writeln!(log, "cancelled");
            return Err(InstallError::Cancelled);
        }
        match receiver.recv_timeout(Duration::from_millis(150)) {
            Ok((stream, line)) => {
                seen = seen.saturating_add(1);
                last_output = Instant::now();
                let masked = masker.apply(&line);
                if let Err(error) = writeln!(log, "[{stream}] {masked}").and_then(|_| log.flush()) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(log_error(error));
                }
                if !masked.trim().is_empty() {
                    tail.push(masked.clone());
                    if tail.len() > 12 {
                        tail.remove(0);
                    }
                }
                sink.emit(InstallProgress {
                    phase,
                    percent: percent_within(base_percent, span, seen),
                    line: Some(masked),
                });
            }
            Err(RecvTimeoutError::Timeout) => {
                if last_output.elapsed() >= idle_hint() {
                    last_output = Instant::now();
                    sink.emit(InstallProgress {
                        phase,
                        percent: percent_within(base_percent, span, seen),
                        line: Some("已 120 秒没有输出，命令可能卡住".to_string()),
                    });
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = child.wait().map_err(|error| InstallError::FileSystem {
        operation: "wait for npm".to_string(),
        detail: error.to_string(),
    })?;
    let exit_code = status.code().unwrap_or(-1);
    writeln!(log, "exitCode={exit_code} endedAt={}", now_rfc3339()).map_err(log_error)?;
    sink.emit(InstallProgress {
        phase,
        percent: base_percent,
        line: Some(masker.apply(&format!(
            "退出码：{exit_code}；日志：{}",
            log_path.display()
        ))),
    });
    Ok((exit_code, tail, log_path))
}

fn spawn_line_reader<R: std::io::Read + Send + 'static>(
    reader: R,
    stream: &'static str,
    sender: Sender<(&'static str, String)>,
) {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(reader);
        let mut bytes = Vec::new();
        loop {
            bytes.clear();
            match reader.read_until(b'\n', &mut bytes) {
                Ok(0) => break,
                Ok(_) => {
                    let line = decode_command_output(&bytes)
                        .trim_end_matches(['\r', '\n'])
                        .to_string();
                    if sender.send((stream, line)).is_err() {
                        break;
                    }
                }
                Err(error) => {
                    let _ = sender.send((stream, format!("读取输出失败：{error}")));
                    break;
                }
            }
        }
    });
}

pub(crate) fn decode_command_output(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_string();
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Globalization::{MultiByteToWideChar, CP_OEMCP};
        if let Ok(length) = i32::try_from(bytes.len()) {
            let size = unsafe {
                MultiByteToWideChar(CP_OEMCP, 0, bytes.as_ptr(), length, std::ptr::null_mut(), 0)
            };
            if size > 0 {
                let mut wide = vec![0u16; size as usize];
                let written = unsafe {
                    MultiByteToWideChar(
                        CP_OEMCP,
                        0,
                        bytes.as_ptr(),
                        length,
                        wide.as_mut_ptr(),
                        size,
                    )
                };
                if written > 0 {
                    return String::from_utf16_lossy(&wide[..written as usize]);
                }
            }
        }
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// 把行号粗略映射进 `[base, base + span]`：行数越多越接近上限，
/// 但永远不越界（真实百分比由阶段推进表达）。
fn percent_within(base: u8, span: u8, seen: u32) -> u8 {
    let step = seen.min(u32::from(span));
    base.saturating_add(step as u8)
}

fn newest_tarball(directory: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(directory).ok()?;
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("tgz") {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        if best
            .as_ref()
            .map(|(time, _)| modified >= *time)
            .unwrap_or(true)
        {
            best = Some((modified, path));
        }
    }
    best.map(|(_, path)| path)
}

/// 6 字节随机十六进制；用于临时区与临时配置文件名。
fn random_suffix() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 6];
    rand::rng().fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

// ---------------------------------------------------------------------------
// 安装执行
// ---------------------------------------------------------------------------

/// 临时区在 Drop 时递归清理；落位成功后 `disarm`，避免误删已生效的前缀。
#[derive(Debug)]
struct TempPrefixGuard {
    path: PathBuf,
    armed: bool,
}

impl TempPrefixGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempPrefixGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

/// 回读校验通过后的包事实。
#[derive(Debug, Clone, PartialEq, Eq)]
struct VerifiedPackage {
    version: String,
    /// 相对包根的口子入口（已去掉前导 `./`）。
    bin_entry: String,
    /// 入口的绝对路径（已确认存在且可执行）。
    bin_path: PathBuf,
}

/// 装填阶段（离线 / 联网）产出的事实。
#[derive(Debug, Clone)]
struct Filled {
    tarball_sha256: String,
    scripts_enabled: bool,
    source: InstallSourceKind,
    npm_path: String,
}

/// 托管安装执行器。所有平台交互都经注入的边界，便于隔离测试。
fn config_protection_error(
    error: crate::modules::model_config::schema_v2::MatchErrorV2,
) -> InstallError {
    let (code, detail) = match error.code.as_str() {
        "native_config_backup_stale" => (
            "native_config_backup_stale",
            "配置在更新期间发生变化，本次更新未完成；原件与保护备份保留",
        ),
        "model_transaction_pending" => (
            "model_transaction_pending",
            "另一个配置事务尚未完成，未继续更新运行程序",
        ),
        _ => (
            "native_config_backup_failed",
            "当前 HOME 的完整配置备份未能核验，未继续更新运行程序",
        ),
    };
    recovery_error(code, detail)
}

pub struct RuntimeInstaller<'a> {
    /// Unique protected update attempt. Unprotected installs have no receipt.
    pub attempt_id: Option<String>,
    pub data_root: &'a Path,
    pub installation_root: Option<PathBuf>,
    /// Required config protection immediately before the admitted program swap.
    pub config_backup: Option<crate::modules::model_config::native_config_backup::UpgradeRequest>,
    pub npm: &'a dyn NpmRunner,
    /// 用于写路径校验的符号链接检查范围（通常是用户主目录）。
    pub home: Option<PathBuf>,
    pub sink: &'a dyn InstallProgressSink,
    pub cancel: CancelFlag,
    /// 入口版本探针（`FZ-47` 的「版本可读」检查）。
    pub probe: &'a dyn VersionProbe,
    /// 已发现的 node 绝对路径；探针与入口启动器都用它。
    pub node_path: Option<PathBuf>,
}

impl<'a> RuntimeInstaller<'a> {
    pub fn new(
        data_root: &'a Path,
        npm: &'a dyn NpmRunner,
        home: Option<PathBuf>,
        sink: &'a dyn InstallProgressSink,
        probe: &'a dyn VersionProbe,
        node_path: Option<PathBuf>,
    ) -> Self {
        Self {
            data_root,
            installation_root: None,
            config_backup: None,
            attempt_id: None,
            npm,
            home,
            sink,
            cancel: CancelFlag::new(),
            probe,
            node_path,
        }
    }

    fn node(&self) -> Option<&Path> {
        self.node_path.as_deref()
    }

    /// 跑一次 npm 安装；遇到 `ENOTEMPTY` 就清理并**重试一次**。
    ///
    /// 真实链路里在**冷缓存**下必现：npm 把平台包（如 `@oven/bun-darwin-arm64`）
    /// 重命名进 `node_modules` 时撞上同名目录，直接以 `ENOTEMPTY` 失败。
    /// 重试前把上一次的产物移走，npm 面对干净前缀即可成功。重试次数固定为 1，
    /// 不做无限重试，失败仍按真实原因上报。
    fn install_with_retry(
        &self,
        temp: &Path,
        request: &NpmInstallRequest,
    ) -> Result<(), InstallError> {
        match self.npm.install_package(request, self.sink, &self.cancel) {
            Ok(_) => Ok(()),
            Err(InstallError::NpmFailed { ref detail, .. }) if detail.contains("ENOTEMPTY") => {
                self.emit(
                    InstallPhase::Installing,
                    40,
                    Some(
                        "npm 在重命名依赖时撞到同名目录（ENOTEMPTY），已清理并重试一次".to_string(),
                    ),
                );
                Self::reset_install_output(temp)?;
                self.npm
                    .install_package(request, self.sink, &self.cancel)
                    .map(|_| ())
            }
            Err(other) => Err(other),
        }
    }

    /// 带脚本重跑前清掉上一次的安装产物。
    ///
    /// 真实链路里这里踩过 npm `ENOTEMPTY`：第二次 `npm install` 要在已有
    /// `node_modules` 上重命名目录，npm 会直接失败。重跑是「重新装一遍」，
    /// 所以先把上一次的产物移走，让 npm 面对一个干净的前缀。
    fn reset_install_output(prefix: &Path) -> Result<(), InstallError> {
        let node_modules = prefix.join("node_modules");
        if node_modules.exists() {
            std::fs::remove_dir_all(&node_modules).map_err(|error| InstallError::FileSystem {
                operation: "reset node_modules before scripts retry".to_string(),
                detail: error.to_string(),
            })?;
        }
        for name in [PROJECT_PACKAGE_FILENAME, "package-lock.json"] {
            let path = prefix.join(name);
            if path.is_file() {
                let _ = std::fs::remove_file(path);
            }
        }
        Ok(())
    }

    /// 执行一次安装。失败时**不改动现有前缀与运行来源**。
    pub fn install(&self, request: &InstallRequest) -> Result<InstallOutcome, InstallError> {
        self.install_inner(request, None, None)
    }

    fn install_inner(
        &self,
        request: &InstallRequest,
        recovery: Option<&RuntimeRecoveryOperation>,
        recovery_service: Option<&dyn RecoveryServiceBoundary>,
    ) -> Result<InstallOutcome, InstallError> {
        self.emit(InstallPhase::Preparing, 2, None);
        self.check_cancel()?;
        if let Some(root) = &self.installation_root {
            if request.prefix != root.join(super::MANAGED_PREFIX_RELATIVE) {
                return Err(recovery_error(
                    "invalid_install_root",
                    "目标必须属于当前 Desktop 安装根",
                ));
            }
            let node = request
                .node_path
                .as_deref()
                .or(self.node())
                .ok_or_else(|| {
                    recovery_error("node_missing", "新版受管入口需要固定的 Node 绝对路径")
                })?;
            paths::validate_executable(node)?;
        }
        let prefix = paths::validate_install_target(&request.prefix, self.home.as_deref())?;
        if recovery.is_none() {
            validate_existing_prefix(&prefix)?;
        }
        ensure_parent_directory(&prefix)?;
        let _lock = TargetFileLock::lock(&prefix).map_err(InstallError::from)?;
        let record_path = super::RuntimeStore::new(self.data_root)
            .path()
            .to_path_buf();
        crate::modules::backup::safety::check_path(self.data_root, &record_path, true)
            .map_err(InstallError::from)?;
        let _record_lock = TargetFileLock::lock(&record_path).map_err(InstallError::from)?;
        let record_before = read_entry_state(&record_path)?;
        let mut source_record =
            match record_before.as_deref() {
                None => super::RuntimeSourceRecord::default(),
                Some(bytes) if recovery.is_some() => {
                    serde_json::from_slice::<super::RuntimeSourceRecord>(bytes).unwrap_or_default()
                }
                Some(bytes) => serde_json::from_slice::<super::RuntimeSourceRecord>(bytes)
                    .map_err(|_| InstallError::FileSystem {
                        operation: "read runtime record".into(),
                        detail: "运行来源记录无效，未覆盖".into(),
                    })?,
            };
        if source_record.schema_version != super::RUNTIME_SCHEMA_VERSION {
            return Err(InstallError::FileSystem {
                operation: "read runtime record".into(),
                detail: "运行来源记录版本不受支持，未覆盖".into(),
            });
        }
        paths::validate_install_target(&prefix, self.home.as_deref())?;
        if let Some(operation) = recovery {
            operation.check_snapshot(self)?;
        } else {
            validate_existing_prefix(&prefix)?;
            if let Some(root) = &self.installation_root {
                let entry = root.join(MANAGED_ENTRY_RELATIVE);
                let existing = prefix.join(MANIFEST_FILENAME).exists();
                if existing {
                    validate_managed_installation(
                        root,
                        request.node_path.as_deref().or(self.node()),
                    )?;
                    let manifest: RuntimeManifest = serde_json::from_slice(
                        &std::fs::read(prefix.join(MANIFEST_FILENAME))
                            .map_err(|e| recovery_error("read_manifest", &e.to_string()))?,
                    )
                    .map_err(|e| recovery_error("read_manifest", &e.to_string()))?;
                    if source_record.source != super::RuntimeSourceKind::Managed
                        || source_record.path.as_deref().map(Path::new) != Some(entry.as_path())
                        || source_record.resolved_version.as_deref()
                            != Some(manifest.version.as_str())
                    {
                        return Err(recovery_error(
                            "source_record_mismatch",
                            "来源记录与受管安装不一致，请先预览恢复",
                        ));
                    }
                } else if read_entry_state(&entry)?.is_some() {
                    return Err(recovery_error(
                        "unmanaged_entry",
                        "已有入口缺少受管包体证明，未覆盖",
                    ));
                }
            }
        }

        let temp = sibling_with_tag(&prefix, "new")?;
        let mut guard = TempPrefixGuard::new(temp.clone());
        std::fs::create_dir_all(&temp).map_err(|error| InstallError::FileSystem {
            operation: "create temporary prefix".to_string(),
            detail: error.to_string(),
        })?;

        let filled = match &request.source {
            InstallSource::Offline { archive } => {
                self.fill_offline(request, &temp, archive, false)?
            }
            InstallSource::Registry { version, proxy } => {
                self.fill_registry(request, &temp, version, proxy.as_ref(), false)?
            }
        };
        self.check_cancel()?;

        let expected = match &request.source {
            InstallSource::Registry { version, .. } if version != default_version() => {
                Some(version.as_str())
            }
            _ => None,
        };
        self.emit(InstallPhase::Verifying, 88, None);
        let verified = verify_package(&temp, expected, self.probe, self.node())?;
        if let Some(operation) = recovery {
            if filled.tarball_sha256 != operation.preview.selected_sha256
                || verified.version != operation.preview.selected_version
            {
                return Err(recovery_error(
                    "recovery_source_changed",
                    "安装产物与已确认的来源摘要或版本不一致",
                ));
            }
        }

        let installed_at = now_rfc3339();
        let mut manifest = RuntimeManifest {
            activation: None,
            package: OFFICIAL_PACKAGE.to_string(),
            version: verified.version.clone(),
            tarball_sha256: filled.tarball_sha256.clone(),
            installed_at: installed_at.clone(),
            npm_path: filled.npm_path.clone(),
            scripts_enabled: filled.scripts_enabled,
            source: filled.source,
        };
        self.write_manifest(&temp, &manifest)?;

        self.emit(InstallPhase::Activating, 95, None);
        // 入口必须指向**落位后**的最终路径：临时区名字里带随机后缀，
        // 若把临时路径写进启动器，替换之后入口就指向一个已经不存在的目录
        // （真实链路里表现为入口 `MODULE_NOT_FOUND`）。
        let program_root = self.installation_root.as_deref().unwrap_or(self.data_root);
        let entry = program_root.join(MANAGED_ENTRY_RELATIVE);
        let final_bin = prefix.join(PACKAGE_SUBPATH).join(&verified.bin_entry);
        if let Some(parent) = entry.parent() {
            if parent.exists() && !parent.is_dir() {
                return Err(InstallError::FileSystem {
                    operation: "validate managed launcher parent".to_string(),
                    detail: "托管入口父目录不是目录，未覆盖".to_string(),
                });
            }
        }
        crate::modules::backup::safety::check_path(program_root, &entry, true)
            .map_err(InstallError::from)?;
        let _entry_lock = TargetFileLock::lock(&entry).map_err(InstallError::from)?;
        let previous_entry = read_entry_state(&entry)?;
        // Freeze exact files before activation; failed commits retain all prior bytes.
        let outcome = InstallOutcome {
            package: OFFICIAL_PACKAGE.to_string(),
            version: verified.version.clone(),
            target: prefix.clone(),
            entry: entry.clone(),
            tarball_sha256: filled.tarball_sha256.clone(),
            source: filled.source,
            scripts_enabled: filled.scripts_enabled,
            npm_path: filled.npm_path.clone(),
            installed_at,
            proxy_used: matches!(
                &request.source,
                InstallSource::Registry { proxy: Some(_), .. }
            ) || matches!(&request.source, InstallSource::Registry { .. })
                && self.npm.configured_proxy(),
        };
        if self.installation_root.is_some()
            || source_record.source != super::RuntimeSourceKind::Explicit
        {
            source_record.source = super::RuntimeSourceKind::Managed;
            source_record.path = Some(entry.to_string_lossy().into_owned());
            source_record.resolved_version = Some(outcome.version.clone());
            source_record.resolved_at = Some(now_rfc3339());
        }
        source_record.push_history(outcome.history_entry("succeeded", None));
        let record_bytes =
            serde_json::to_vec_pretty(&source_record).map_err(|e| InstallError::FileSystem {
                operation: "serialize runtime record".into(),
                detail: e.to_string(),
            })?;
        let mut record_written = false;
        self.check_cancel()?;
        if let Some(operation) = recovery {
            operation.check_snapshot(self)?;
            if recovery_service
                .ok_or_else(|| recovery_error("recovery_service_missing", "恢复缺少服务归属边界"))?
                .snapshot()?
                != RecoveryServiceState::Stopped
            {
                return Err(recovery_error(
                    "recovery_service_changed",
                    "替换前服务状态已改变，保留旧程序",
                ));
            }
            operation.verify_metadata_backup(self)?;
        }
        let config_protection = self
            .config_backup
            .as_ref()
            .map(|request| {
                crate::modules::model_config::native_config_backup::protect_upgrade(
                    self.data_root,
                    request,
                )
                .map_err(config_protection_error)
            })
            .transpose()?;
        let retired = recovery.map(|op| op.preview.retained_prefix.as_path());
        let mut replacement = atomic_replace_prefix_retaining(&temp, &prefix, retired)?;
        let activation = (|| {
            write_entry(
                &entry,
                request.node_path.as_deref().or(self.node()),
                &final_bin,
            )?;
            // Only record activation after the verified package and final launcher land.
            let activation_attempt = self.attempt_id.clone().or_else(|| {
                self.installation_root
                    .as_ref()
                    .map(|_| uuid::Uuid::new_v4().to_string())
            });
            if let Some(attempt_id) = &activation_attempt {
                manifest.activation = Some(
                    super::protection::activation_proof(
                        &prefix,
                        attempt_id,
                        &verified.bin_entry,
                        request
                            .node_path
                            .as_deref()
                            .or(self.node())
                            .ok_or_else(|| {
                                recovery_error("node_missing", "激活证明需要固定的 Node 绝对路径")
                            })?,
                    )
                    .map_err(InstallError::from)?,
                );
                self.write_manifest(&prefix, &manifest)?;
                replacement
                    .expected_manifests
                    .push(serde_json::to_vec_pretty(&manifest).map_err(|e| {
                        InstallError::FileSystem {
                            operation: "capture activation manifest".into(),
                            detail: e.to_string(),
                        }
                    })?);
                crate::modules::backup::safety::sync_directories(
                    program_root,
                    entry.parent().expect("managed entry parent"),
                )
                .map_err(InstallError::from)?;
                crate::modules::backup::safety::sync_directories(&prefix, &prefix)
                    .map_err(InstallError::from)?;
            }
            verify_package(&prefix, Some(&verified.version), self.probe, self.node())?;
            paths::validate_executable(&entry)?;
            let expected_manifest = serde_json::to_vec_pretty(&manifest)
                .map_err(|e| recovery_error("manifest_readback", &e.to_string()))?;
            if std::fs::read(prefix.join(MANIFEST_FILENAME))
                .ok()
                .as_deref()
                != Some(expected_manifest.as_slice())
                || read_entry_state(&entry)?.as_deref()
                    != Some(
                        entry_script(request.node_path.as_deref().or(self.node()), &final_bin)
                            .as_bytes(),
                    )
            {
                return Err(recovery_error(
                    "activation_readback",
                    "包体、入口或清单读回不一致",
                ));
            }
            if read_entry_state(&record_path)? != record_before {
                return Err(InstallError::FileSystem {
                    operation: "commit runtime record".into(),
                    detail: "运行来源记录已被外部修改，未覆盖".into(),
                });
            }
            if let Some(config) = &config_protection {
                config.verify().map_err(config_protection_error)?;
            }
            atomic_write(&record_path, &record_bytes, 0o600).map_err(InstallError::from)?;
            record_written = true;
            if std::fs::read(&record_path).ok().as_deref() != Some(record_bytes.as_slice()) {
                return Err(InstallError::FileSystem {
                    operation: "read back runtime record".into(),
                    detail: "运行来源记录写后读回不同".into(),
                });
            }
            Ok::<(), InstallError>(())
        })();
        if let Err(error) = activation {
            let source_restore = if record_written {
                if read_entry_state(&record_path).ok().flatten().as_deref()
                    == Some(record_bytes.as_slice())
                {
                    restore_entry_state(&record_path, record_before.as_deref(), 0o600)
                } else {
                    Err(InstallError::FileSystem {
                        operation: "rollback source record".into(),
                        detail: "来源记录已被外部修改，未覆盖".into(),
                    })
                }
            } else {
                Ok(())
            };
            let expected_entry =
                entry_script(request.node_path.as_deref().or(self.node()), &final_bin);
            let current_entry = read_entry_state(&entry);
            let entry_restore = match current_entry {
                Ok(ref current) if current.as_deref() == Some(expected_entry.as_bytes()) => {
                    restore_entry_state(&entry, previous_entry.as_deref(), 0o755)
                }
                Ok(ref current) if current == &previous_entry => Ok(()),
                _ => Err(InstallError::FileSystem {
                    operation: "restore managed launcher".into(),
                    detail: "入口已被外部修改，未覆盖".into(),
                }),
            };
            let prefix_restore = replacement.rollback();
            if source_restore.is_err() || entry_restore.is_err() || prefix_restore.is_err() {
                return Err(InstallError::FileSystem {
                    operation: "rollback failed activation".to_string(),
                    detail: format!("{}; install state retained for recovery", error.message()),
                });
            }
            return Err(error);
        }
        if recovery.is_none() {
            replacement.commit();
        }
        guard.disarm();

        self.emit(InstallPhase::Done, 100, None);
        Ok(outcome)
    }

    fn fill_offline(
        &self,
        request: &InstallRequest,
        temp: &Path,
        archive: &Path,
        versioned: bool,
    ) -> Result<Filled, InstallError> {
        self.emit(InstallPhase::Validating, 8, None);
        // 先做 `FZ-49` 校验：读遍每一条，越界 / 链接 / 超限一律整体拒绝，
        // **在任何展开动作之前**就把不合格的归档挡掉。
        let inspection = archive::inspect(archive, None)?;
        let pinned = if versioned {
            Some(self::versioned::pin_archive(temp, archive)?)
        } else {
            None
        };
        let archive = pinned
            .as_ref()
            .map(|(path, _, _)| path.as_path())
            .unwrap_or(archive);
        let spec = pinned
            .as_ref()
            .map(|(_, spec, _)| spec.clone())
            .unwrap_or_else(|| archive.to_string_lossy().into_owned());
        self.check_cancel()?;
        self.emit(
            InstallPhase::Extracting,
            25,
            Some(format!("展开离线包（{} 个条目）", inspection.entries)),
        );
        // 加固展开（逐条规范化 + 拒绝链接条目 + 保留可执行位）。
        let package_root = temp.join(PACKAGE_SUBPATH);
        archive::extract(archive, None, &package_root)?;
        write_project_package(temp, &inspection.version)?;

        // 官方包**不含** node_modules（依赖由 registry 提供），所以光展开是跑不起来的。
        // 因此离线导入仍需 npm 补齐依赖与入口链接，但一律走 `--offline`：
        // 只读本机缓存，绝不联网（用户的离线前提不被破坏）。
        // npm 缺失时直接阻断，而不是交出一个装上就跑不起来的前缀。
        let npm_path = request.npm_path.clone().ok_or(InstallError::NpmMissing)?;
        let node_dir = self
            .node_path
            .as_ref()
            .and_then(|node| node.parent().map(Path::to_path_buf));

        self.install_with_retry(
            temp,
            &NpmInstallRequest {
                npm_path: npm_path.clone(),
                node_dir: node_dir.clone(),
                prefix: temp.to_path_buf(),
                // 本地归档路径即安装源；`--offline` 保证只用缓存。
                version: spec.clone(),
                proxy: None,
                scripts_enabled: false,
                offline: true,
            },
        )?;
        self.check_cancel()?;

        if versioned {
            self::versioned::materialize_bun(temp)?;
        }
        let mut scripts_enabled = false;
        if let Err(error) = verify_package(temp, Some(&inspection.version), self.probe, self.node())
        {
            if error != InstallError::ScriptsRequired || !request.allow_scripts {
                return Err(error);
            }
            scripts_enabled = true;
            self.emit(
                InstallPhase::Installing,
                62,
                Some("按你的确认带安装脚本重跑一次".to_string()),
            );
            Self::reset_install_output(temp)?;
            self.npm.install_package(
                &NpmInstallRequest {
                    npm_path: npm_path.clone(),
                    node_dir,
                    prefix: temp.to_path_buf(),
                    version: spec.clone(),
                    proxy: None,
                    scripts_enabled: true,
                    offline: true,
                },
                self.sink,
                &self.cancel,
            )?;
            self.check_cancel()?;
        }

        if let Some((path, _, sha)) = &pinned {
            self::versioned::materialize_bun(temp)?;
            self::versioned::verify_source_after_install(temp, path, sha)?;
        }
        Ok(Filled {
            tarball_sha256: inspection.sha256,
            scripts_enabled,
            source: InstallSourceKind::Offline,
            npm_path: npm_path.to_string_lossy().into_owned(),
        })
    }

    fn fill_registry(
        &self,
        request: &InstallRequest,
        temp: &Path,
        version: &str,
        proxy: Option<&ProxyConfig>,
        versioned: bool,
    ) -> Result<Filled, InstallError> {
        let npm_path = request.npm_path.clone().ok_or(InstallError::NpmMissing)?;
        if let Some(proxy) = proxy {
            proxy.validate()?;
        }
        let node_dir = request
            .node_path
            .as_ref()
            .and_then(|node| node.parent().map(Path::to_path_buf));

        let downloads = temp.join(".downloads");
        let tarball = self.npm.pack(
            &NpmPackRequest {
                npm_path: npm_path.clone(),
                node_dir: node_dir.clone(),
                version: version.to_string(),
                proxy: proxy.cloned(),
                work_dir: downloads,
            },
            self.sink,
            &self.cancel,
        )?;
        self.check_cancel()?;

        // 下载物同样过一遍 `FZ-49` 校验：包名、版本与入口都以此为准。
        let inspection = archive::inspect(&tarball, None)?;
        let pinned = if versioned {
            Some(self::versioned::pin_archive(temp, &tarball)?)
        } else {
            None
        };
        let tarball = pinned.as_ref().map(|(path, _, _)| path).unwrap_or(&tarball);
        let spec = pinned
            .as_ref()
            .map(|(_, spec, _)| spec.clone())
            .unwrap_or_else(|| tarball.to_string_lossy().into_owned());

        self.emit(InstallPhase::Installing, 45, None);
        self.install_with_retry(
            temp,
            &NpmInstallRequest {
                npm_path: npm_path.clone(),
                node_dir: node_dir.clone(),
                prefix: temp.to_path_buf(),
                version: spec.clone(),
                proxy: proxy.cloned(),
                scripts_enabled: false,
                offline: false,
            },
        )?;
        self.check_cancel()?;

        if versioned {
            self::versioned::materialize_bun(temp)?;
        }
        let mut scripts_enabled = false;
        if let Err(error) = verify_package(temp, Some(&inspection.version), self.probe, self.node())
        {
            if error != InstallError::ScriptsRequired || !request.allow_scripts {
                return Err(error);
            }
            // 用户显式允许后才带脚本重跑一次（`FZ-50`）。高风险：会执行包内代码。
            scripts_enabled = true;
            self.emit(
                InstallPhase::Installing,
                62,
                Some("按你的确认带安装脚本重跑一次".to_string()),
            );
            Self::reset_install_output(temp)?;
            self.npm.install_package(
                &NpmInstallRequest {
                    npm_path: npm_path.clone(),
                    node_dir,
                    prefix: temp.to_path_buf(),
                    version: spec.clone(),
                    proxy: proxy.cloned(),
                    scripts_enabled: true,
                    offline: false,
                },
                self.sink,
                &self.cancel,
            )?;
            self.check_cancel()?;
        }

        if let Some((path, _, sha)) = &pinned {
            self::versioned::materialize_bun(temp)?;
            self::versioned::verify_source_after_install(temp, path, sha)?;
        }
        Ok(Filled {
            tarball_sha256: inspection.sha256,
            scripts_enabled,
            source: InstallSourceKind::Registry,
            npm_path: npm_path.to_string_lossy().into_owned(),
        })
    }

    fn write_manifest(
        &self,
        prefix: &Path,
        manifest: &RuntimeManifest,
    ) -> Result<(), InstallError> {
        let payload =
            serde_json::to_vec_pretty(manifest).map_err(|error| InstallError::FileSystem {
                operation: "serialize runtime manifest".to_string(),
                detail: error.to_string(),
            })?;
        atomic_write(&prefix.join(MANIFEST_FILENAME), &payload, 0o644).map_err(InstallError::from)
    }

    fn emit(&self, phase: InstallPhase, percent: u8, line: Option<String>) {
        self.sink.emit(InstallProgress {
            phase,
            percent,
            line,
        });
    }

    fn check_cancel(&self) -> Result<(), InstallError> {
        if self.cancel.is_cancelled() {
            return Err(InstallError::Cancelled);
        }
        Ok(())
    }
}

/// 回读 `node_modules/@bitkyc08/opencodex/package.json` 校验包事实，
/// 并用探针**真的跑一次入口读版本**（`FZ-47` 的「入口可执行 + 版本可读」）。
fn verify_package(
    prefix: &Path,
    expected: Option<&str>,
    probe: &dyn VersionProbe,
    node: Option<&Path>,
) -> Result<VerifiedPackage, InstallError> {
    let package_root = prefix.join(PACKAGE_SUBPATH);
    crate::modules::backup::safety::check_path(prefix, &package_root.join("package.json"), false)
        .map_err(InstallError::from)?;
    let raw = std::fs::read(package_root.join("package.json")).map_err(|error| {
        InstallError::FileSystem {
            operation: "read installed package.json".to_string(),
            detail: error.to_string(),
        }
    })?;
    let json: serde_json::Value =
        serde_json::from_slice(&raw).map_err(|error| InstallError::FileSystem {
            operation: "parse installed package.json".to_string(),
            detail: error.to_string(),
        })?;

    let name = json
        .get("name")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_string();
    if name != OFFICIAL_PACKAGE {
        return Err(InstallError::PackageNameMismatch { found: name });
    }
    let version = json
        .get("version")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_string();
    if version.is_empty() {
        return Err(InstallError::VersionMismatch {
            expected: expected.unwrap_or(default_version()).to_string(),
            found: "(缺失)".to_string(),
        });
    }
    if let Some(expected) = expected {
        if version != expected {
            return Err(InstallError::VersionMismatch {
                expected: expected.to_string(),
                found: version,
            });
        }
    }

    let bin_entry = archive::resolve_bin(&json).ok_or(InstallError::ScriptsRequired)?;
    let relative = normalize_bin(&bin_entry);
    if relative.is_empty() {
        return Err(InstallError::ScriptsRequired);
    }
    let bin_path = package_root.join(&relative);
    crate::modules::backup::safety::check_path(prefix, &bin_path, true)
        .map_err(InstallError::from)?;
    if !is_executable_file(&bin_path) {
        // 入口缺失 / 不可执行：可能是包内脚本尚未运行（`FZ-50`）。
        return Err(InstallError::ScriptsRequired);
    }

    // 「版本可读」：真的跑一次入口。装上却跑不起来的前缀不能算装好——
    // 官方包的 bun 依赖就是在这一步暴露出来的（安装脚本未跑时入口会说缺依赖）。
    let probed = probe.probe(node, &bin_path);
    let Some(probed) = probed else {
        return Err(InstallError::ScriptsRequired);
    };
    if probed != version {
        return Err(InstallError::VersionMismatch {
            expected: version,
            found: probed,
        });
    }

    Ok(VerifiedPackage {
        version: probed,
        bin_entry: relative,
        bin_path,
    })
}

/// 去掉 `bin` 里的前导 `./`，并拒绝试图逃出包根的写法。
fn normalize_bin(entry: &str) -> String {
    let trimmed = entry.trim();
    let trimmed = trimmed.strip_prefix("./").unwrap_or(trimmed);
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.contains(['\\', ':'])
        || trimmed
            .split('/')
            .any(|part| part == ".." || part == "." || part.is_empty())
    {
        return String::new();
    }
    trimmed.to_string()
}

fn is_executable_file(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .map(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        std::fs::metadata(path)
            .map(|metadata| metadata.is_file())
            .unwrap_or(false)
    }
}

fn validate_existing_prefix(prefix: &Path) -> Result<(), InstallError> {
    if !prefix.exists() {
        return Ok(());
    }
    let has_entries = std::fs::read_dir(prefix)
        .map_err(|error| InstallError::FileSystem {
            operation: "inspect existing install target".to_string(),
            detail: error.to_string(),
        })?
        .next()
        .is_some();
    if !has_entries {
        return Ok(());
    }
    let manifest_path = prefix.join(MANIFEST_FILENAME);
    crate::modules::backup::safety::check_path(prefix, &manifest_path, false)
        .map_err(InstallError::from)?;
    let manifest: RuntimeManifest =
        serde_json::from_slice(&std::fs::read(&manifest_path).map_err(|_| {
            InstallError::FileSystem {
                operation: "validate existing install target".to_string(),
                detail: "已有非空目录不是受管 OpenCodex 安装，未覆盖".to_string(),
            }
        })?)
        .map_err(|_| InstallError::FileSystem {
            operation: "validate existing install target".to_string(),
            detail: "已有安装清单无效，未覆盖".to_string(),
        })?;
    if manifest.package != OFFICIAL_PACKAGE || manifest.version.is_empty() {
        return Err(InstallError::FileSystem {
            operation: "validate existing install target".to_string(),
            detail: "已有目录不是受管 OpenCodex 安装，未覆盖".to_string(),
        });
    }
    let package_json = prefix.join(PACKAGE_SUBPATH).join("package.json");
    crate::modules::backup::safety::check_path(prefix, &package_json, false)
        .map_err(InstallError::from)?;
    let package: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&package_json).map_err(|_| {
            InstallError::FileSystem {
                operation: "validate existing install target".to_string(),
                detail: "受管安装缺少官方包清单，未覆盖".to_string(),
            }
        })?)
        .map_err(|_| InstallError::FileSystem {
            operation: "validate existing install target".to_string(),
            detail: "受管安装包清单无效，未覆盖".to_string(),
        })?;
    if package.get("name").and_then(|value| value.as_str()) != Some(OFFICIAL_PACKAGE)
        || package.get("version").and_then(|value| value.as_str())
            != Some(manifest.version.as_str())
    {
        return Err(InstallError::FileSystem {
            operation: "validate existing install target".to_string(),
            detail: "受管安装包与清单不一致，未覆盖".to_string(),
        });
    }
    Ok(())
}

fn read_entry_state(entry: &Path) -> Result<Option<Vec<u8>>, InstallError> {
    match std::fs::symlink_metadata(entry) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            Err(InstallError::FileSystem {
                operation: "inspect managed launcher".to_string(),
                detail: "托管入口不是普通文件，未覆盖".to_string(),
            })
        }
        Ok(_) => std::fs::read(entry)
            .map(Some)
            .map_err(|error| InstallError::FileSystem {
                operation: "read managed launcher".to_string(),
                detail: error.to_string(),
            }),
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(None)
        }
        Err(error) => Err(InstallError::FileSystem {
            operation: "inspect managed launcher".to_string(),
            detail: error.to_string(),
        }),
    }
}

fn restore_entry_state(
    entry: &Path,
    previous: Option<&[u8]>,
    mode: u32,
) -> Result<(), InstallError> {
    match previous {
        Some(bytes) => atomic_write(entry, bytes, mode).map_err(InstallError::from),
        None => match std::fs::symlink_metadata(entry) {
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
            {
                Ok(())
            }
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
                Err(InstallError::FileSystem {
                    operation: "restore managed launcher".to_string(),
                    detail: "入口回滚遇到非普通文件".to_string(),
                })
            }
            Ok(_) => std::fs::remove_file(entry).map_err(|error| InstallError::FileSystem {
                operation: "restore managed launcher".to_string(),
                detail: error.to_string(),
            }),
            Err(error) => Err(InstallError::FileSystem {
                operation: "restore managed launcher".to_string(),
                detail: error.to_string(),
            }),
        },
    }
}

/// 前缀根的私有项目 `package.json`：让前缀等价一个可重装的 npm 项目。
fn write_project_package(prefix: &Path, version: &str) -> Result<(), InstallError> {
    let payload = serde_json::json!({
        "name": "opencodex-managed",
        "private": true,
        "version": "0.0.0",
        "dependencies": { OFFICIAL_PACKAGE: version },
    });
    let bytes = serde_json::to_vec_pretty(&payload).map_err(|error| InstallError::FileSystem {
        operation: "serialize project package.json".to_string(),
        detail: error.to_string(),
    })?;
    atomic_write(&prefix.join(PROJECT_PACKAGE_FILENAME), &bytes, 0o644).map_err(InstallError::from)
}

/// 稳定入口 `<数据根>/runtime/bin/ocx`：绝对 node + 包内入口的启动器。
///
/// 不指向 `node_modules/.bin`（`FZ-47`），也不依赖 PATH。
fn write_entry(entry: &Path, node: Option<&Path>, script: &Path) -> Result<(), InstallError> {
    let content = entry_script(node, script);
    if let Some(parent) = entry.parent() {
        std::fs::create_dir_all(parent).map_err(|error| InstallError::FileSystem {
            operation: "create runtime bin directory".to_string(),
            detail: error.to_string(),
        })?;
    }
    atomic_write(entry, content.as_bytes(), 0o755).map_err(InstallError::from)
}

#[cfg(not(windows))]
pub(crate) fn entry_script(node: Option<&Path>, script: &Path) -> String {
    let script = shell_quote(script);
    match node {
        Some(node) => format!(
            "#!/bin/sh\n# OpenCodex 托管入口：由 OpenCodeX 桌面管理器生成，卸载托管包体时一并移除。\nexec {} {} \"$@\"\n",
            shell_quote(node),
            script
        ),
        None => format!(
            "#!/bin/sh\n# OpenCodex 托管入口：由桌面管理器生成；未记录 node 绝对路径，回落 env node。\nexec env node {} \"$@\"\n",
            script
        ),
    }
}

#[cfg(not(windows))]
fn shell_quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
}

#[cfg(windows)]
pub(crate) fn entry_script(node: Option<&Path>, script: &Path) -> String {
    // 路径始终引用，禁用 ! 展开，%% 保留路径中的字面百分号；参数由 Rust
    // Command 的 batch 转义处理，禁止手拼 cmd.exe 参数。
    // Install target validation stores native separators. The resolver may
    // receive an equivalent ordinary Windows path with '/' components. Produce
    // the same launcher bytes for both; preserve all other path/escaping checks.
    let quote = |path: &Path| {
        format!(
            "\"{}\"",
            path.to_string_lossy().replace('/', "\\").replace('%', "%%")
        )
    };
    let node = node.map(quote).unwrap_or_else(|| "node.exe".to_string());
    format!(
        "@echo off\r\n\"%SystemRoot%\\System32\\chcp.com\" 65001 >nul\r\nsetlocal DisableDelayedExpansion\r\n{node} {} %*\r\nexit /b %errorlevel%\r\n",
        quote(script),
    )
}

/// 原子落位：现有前缀先改名让位，新前缀就位后再删旧；失败则把旧前缀改回来。
struct PrefixReplacement {
    prefix: PathBuf,
    retired: Option<PathBuf>,
    expected_manifests: Vec<Vec<u8>>,
}

impl PrefixReplacement {
    fn commit(&self) {
        if let Some(retired) = &self.retired {
            let _ = std::fs::remove_dir_all(retired);
        }
    }

    fn rollback(&self) -> Result<(), InstallError> {
        if self.prefix.exists() {
            let current = std::fs::read(self.prefix.join(MANIFEST_FILENAME)).map_err(|e| {
                InstallError::FileSystem {
                    operation: "inspect rollback prefix".into(),
                    detail: e.to_string(),
                }
            })?;
            if !self.expected_manifests.contains(&current)
                || crate::modules::backup::safety::inspect(&self.prefix).is_err()
            {
                return Err(InstallError::FileSystem {
                    operation: "rollback new install prefix".into(),
                    detail: "新前缀已被外部修改，保留原件与旧包".into(),
                });
            }
            std::fs::remove_dir_all(&self.prefix).map_err(|error| InstallError::FileSystem {
                operation: "rollback new install prefix".to_string(),
                detail: error.to_string(),
            })?;
        }
        if let Some(retired) = &self.retired {
            crate::infrastructure::platform::rename(retired, &self.prefix).map_err(|error| {
                InstallError::FileSystem {
                    operation: "restore previous install prefix".to_string(),
                    detail: error.to_string(),
                }
            })?;
        }
        Ok(())
    }
}

/// Wait only at the owned staging boundary on Windows sharing/access errors.
/// Never remove a target or overwrite a directory created while waiting; a
/// changed manifest is rejected. Original backup/rollback ownership is retained.
fn activate_staged_prefix(temp: &Path, prefix: &Path, manifest: &[u8]) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match std::fs::symlink_metadata(prefix) {
                Ok(_) => {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::AlreadyExists,
                        "activation target appeared while waiting",
                    ))
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            if std::fs::read(temp.join(MANIFEST_FILENAME))? != manifest
                || crate::modules::backup::safety::inspect(temp).is_err()
            {
                return Err(std::io::Error::other(
                    "verified staging identity changed while waiting",
                ));
            }
            match std::fs::rename(temp, prefix) {
                Err(error)
                    if matches!(error.raw_os_error(), Some(5 | 32 | 33))
                        && Instant::now() < deadline =>
                {
                    std::thread::sleep(Duration::from_millis(50));
                }
                result => return result,
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = manifest;
        crate::infrastructure::platform::rename(temp, prefix)
    }
}

fn atomic_replace_prefix_retaining(
    temp: &Path,
    prefix: &Path,
    retained: Option<&Path>,
) -> Result<PrefixReplacement, InstallError> {
    let expected_manifests = vec![std::fs::read(temp.join(MANIFEST_FILENAME)).map_err(|e| {
        InstallError::FileSystem {
            operation: "capture new manifest".into(),
            detail: e.to_string(),
        }
    })?];
    if !prefix.exists() {
        activate_staged_prefix(temp, prefix, &expected_manifests[0]).map_err(|error| {
            InstallError::FileSystem {
                operation: "activate temporary prefix".to_string(),
                detail: error.to_string(),
            }
        })?;
        return Ok(PrefixReplacement {
            prefix: prefix.to_path_buf(),
            retired: None,
            expected_manifests,
        });
    }
    let retired = match retained {
        Some(path) => {
            if path
                .try_exists()
                .map_err(|e| recovery_error("inspect_backup", &e.to_string()))?
            {
                return Err(recovery_error("backup_exists", "恢复备份已存在，未覆盖"));
            }
            path.to_path_buf()
        }
        None => sibling_with_tag(prefix, "old")?,
    };
    crate::infrastructure::platform::rename(prefix, &retired).map_err(|error| {
        InstallError::FileSystem {
            operation: "retire existing prefix".to_string(),
            detail: error.to_string(),
        }
    })?;
    match activate_staged_prefix(temp, prefix, &expected_manifests[0]) {
        Ok(()) => Ok(PrefixReplacement {
            prefix: prefix.to_path_buf(),
            retired: Some(retired),
            expected_manifests,
        }),
        Err(error) => {
            // 回滚：旧前缀必须回到原位，否则用户会「装了个空的」。
            if let Err(restore_error) = crate::infrastructure::platform::rename(&retired, prefix) {
                return Err(InstallError::FileSystem {
                    operation: "restore previous install prefix".into(),
                    detail: format!("activation: {error}; restore: {restore_error}; previous package retained at {}", retired.display()),
                });
            }
            Err(InstallError::FileSystem {
                operation: "activate temporary prefix".to_string(),
                detail: error.to_string(),
            })
        }
    }
}

/// `<父目录>` 必须存在；不存在就建出来（默认前缀在数据根内，属我们的地盘）。
fn ensure_parent_directory(prefix: &Path) -> Result<(), InstallError> {
    let parent = prefix.parent().ok_or(InstallError::FileSystem {
        operation: "resolve install parent".to_string(),
        detail: "安装位置没有父目录".to_string(),
    })?;
    std::fs::create_dir_all(parent).map_err(|error| InstallError::FileSystem {
        operation: "create install parent directory".to_string(),
        detail: error.to_string(),
    })
}

/// `<目标>.<tag>-<随机>`；与目标同父目录，保证 `rename` 是原子的。
fn sibling_with_tag(target: &Path, tag: &str) -> Result<PathBuf, InstallError> {
    let name = target.file_name().ok_or(InstallError::FileSystem {
        operation: "resolve prefix name".to_string(),
        detail: "安装位置没有目录名".to_string(),
    })?;
    let mut file_name = name.to_os_string();
    file_name.push(format!(".{tag}-{}", random_suffix()));
    Ok(target.with_file_name(file_name))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    /// 测试沿用旧常量名以保持断言可读；取值来自固化默认。
    const DEFAULT_VERSION: &str = "latest";
    use crate::modules::runtime::archive::{self, ArchiveRejection};
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Mutex;

    // ---- 测试夹具：造官方离线包 ----

    fn official_json(version: &str) -> serde_json::Value {
        serde_json::json!({
            "name": OFFICIAL_PACKAGE,
            "version": version,
            "bin": { "ocx": "bin/ocx.js" },
        })
    }

    fn build_tgz(
        dir: &Path,
        file_name: &str,
        package_json: serde_json::Value,
        extra: &[(&str, &[u8])],
    ) -> PathBuf {
        let path = dir.join(file_name);
        let file = std::fs::File::create(&path).expect("create tgz");
        let encoder = GzEncoder::new(file, Compression::fast());
        let mut builder = tar::Builder::new(encoder);
        let payload = serde_json::to_vec_pretty(&package_json).expect("serialize package.json");
        let mut header = tar::Header::new_gnu();
        header.set_size(payload.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder
            .append_data(&mut header, "package/package.json", payload.as_slice())
            .expect("append package.json");
        for (name, body) in extra {
            let mut header = tar::Header::new_gnu();
            header.set_size(body.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder
                .append_data(&mut header, *name, *body)
                .expect("append entry");
        }
        builder
            .into_inner()
            .expect("finish tar")
            .finish()
            .expect("finish gzip");
        path
    }

    fn official_package(dir: &Path, version: &str) -> PathBuf {
        build_tgz(
            dir,
            &format!("bitkyc08-opencodex-{version}.tgz"),
            official_json(version),
            &[(
                "package/bin/ocx.js",
                b"#!/usr/bin/env node\nconsole.log('ocx')\n",
            )],
        )
    }

    /// 单测里的安装器：版本探针固定回复，避免真的起子进程。
    fn installer<'a>(
        data_root: &'a Path,
        npm: &'a dyn NpmRunner,
        sink: &'a dyn InstallProgressSink,
        home: Option<PathBuf>,
        probe: &'a dyn VersionProbe,
    ) -> RuntimeInstaller<'a> {
        RuntimeInstaller::new(data_root, npm, home, sink, probe, None)
    }

    /// 只在「第二次探针」才成功的探针，用来复现官方包的真实形态：
    /// 入口文件在归档里就有，但依赖未装好时**跑不起来**。
    struct GatedProbe {
        calls: Mutex<usize>,
    }

    impl GatedProbe {
        fn new() -> Self {
            Self {
                calls: Mutex::new(0),
            }
        }
    }

    impl VersionProbe for GatedProbe {
        fn probe(&self, _node: Option<&Path>, _script: &Path) -> Option<String> {
            let mut calls = self.calls.lock().expect("probe lock");
            *calls += 1;
            if *calls >= 2 {
                Some("0.3.1".to_string())
            } else {
                None
            }
        }
    }

    fn prefix_of(data_root: &Path) -> PathBuf {
        data_root.join(super::super::MANAGED_PREFIX_RELATIVE)
    }

    // ---- 假 npm ----

    struct FakeNpm {
        tarball: PathBuf,
        /// 模拟「入口由安装脚本生成」：不带脚本时删除入口。
        require_scripts: bool,
        calls: Mutex<Vec<bool>>,
    }

    impl FakeNpm {
        fn new(tarball: PathBuf) -> Self {
            Self {
                tarball,
                require_scripts: false,
                calls: Mutex::new(Vec::new()),
            }
        }

        fn calls(&self) -> Vec<bool> {
            self.calls
                .lock()
                .map(|calls| calls.clone())
                .unwrap_or_default()
        }
    }

    impl NpmRunner for FakeNpm {
        fn pack(
            &self,
            request: &NpmPackRequest,
            sink: &dyn InstallProgressSink,
            _cancel: &CancelFlag,
        ) -> Result<PathBuf, InstallError> {
            std::fs::create_dir_all(&request.work_dir).map_err(|error| {
                InstallError::FileSystem {
                    operation: "fake pack".to_string(),
                    detail: error.to_string(),
                }
            })?;
            sink.emit(InstallProgress {
                phase: InstallPhase::Downloading,
                percent: 10,
                line: Some(format!("fake npm pack {}", request.version)),
            });
            let name = self
                .tarball
                .file_name()
                .ok_or(InstallError::NpmMissing)?
                .to_os_string();
            let dest = request.work_dir.join(name);
            std::fs::copy(&self.tarball, &dest).map_err(|error| InstallError::FileSystem {
                operation: "fake pack copy".to_string(),
                detail: error.to_string(),
            })?;
            Ok(dest)
        }

        fn install_package(
            &self,
            request: &NpmInstallRequest,
            sink: &dyn InstallProgressSink,
            _cancel: &CancelFlag,
        ) -> Result<NpmOutcome, InstallError> {
            if let Ok(mut calls) = self.calls.lock() {
                calls.push(request.scripts_enabled);
            }
            sink.emit(InstallProgress {
                phase: InstallPhase::Installing,
                percent: 50,
                line: Some(format!("fake npm install {}", request.version)),
            });
            let package_root = request.prefix.join(PACKAGE_SUBPATH);
            // This fake represents npm replacing the package in its owned
            // staging prefix, not a second archive overlay onto existing files.
            if package_root.exists() {
                std::fs::remove_dir_all(&package_root).unwrap();
            }
            archive::extract(&self.tarball, None, &package_root)?;
            if self.require_scripts && !request.scripts_enabled {
                let _ = std::fs::remove_file(package_root.join("bin/ocx.js"));
            }
            std::fs::write(request.prefix.join("package-lock.json"), b"{}").map_err(|error| {
                InstallError::FileSystem {
                    operation: "fake lock".to_string(),
                    detail: error.to_string(),
                }
            })?;
            Ok(NpmOutcome { exit_code: 0 })
        }
    }

    fn offline_request(prefix: PathBuf, archive: PathBuf, npm_path: PathBuf) -> InstallRequest {
        InstallRequest {
            prefix,
            source: InstallSource::Offline { archive },
            allow_scripts: false,
            npm_path: Some(npm_path),
            node_path: None,
        }
    }

    fn registry_request(prefix: PathBuf, version: &str, npm: &Path) -> InstallRequest {
        InstallRequest {
            prefix,
            source: InstallSource::Registry {
                version: version.to_string(),
                proxy: None,
            },
            allow_scripts: false,
            npm_path: Some(npm.to_path_buf()),
            node_path: None,
        }
    }

    #[test]
    fn protected_install_only_marks_and_reconciles_activation_after_successful_probe() {
        use crate::modules::{
            backup::manager,
            preferences::{Preferences, PreferencesStore},
            runtime::protection,
        };
        for probe_succeeds in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let data_root = root.path().join("data");
            crate::modules::data_root::initialize(&data_root).unwrap();
            PreferencesStore::new(&data_root)
                .save(&Preferences::default())
                .unwrap();
            let guard = manager::begin_preferences_protection(&data_root, true).unwrap();
            let node = root
                .path()
                .join(if cfg!(windows) { "node.exe" } else { "node" });
            write_executable(&node);
            let mut receipt = protection::PanelProtection::arm(
                &data_root,
                &guard,
                &prefix_of(&data_root),
                "0.3.1",
                Some(&node),
            )
            .unwrap()
            .unwrap();
            let npm = FakeNpm::new(official_package(root.path(), "0.3.1"));
            let npm_path = root.path().join("npm");
            write_executable(&npm_path);
            let sink = RecordingProgressSink::default();
            let probe = FixedVersionProbe {
                version: probe_succeeds.then(|| "0.3.1".into()),
            };
            let mut installer =
                installer(&data_root, &npm, &sink, Some(root.path().into()), &probe);
            installer.attempt_id = Some(receipt.attempt_id());
            installer.node_path = Some(node);
            let result =
                installer.install(&registry_request(prefix_of(&data_root), "0.3.1", &npm_path));
            if probe_succeeds {
                result.unwrap();
                let manifest: RuntimeManifest = serde_json::from_slice(
                    &std::fs::read(prefix_of(&data_root).join(MANIFEST_FILENAME)).unwrap(),
                )
                .unwrap();
                assert!(manifest.activation.is_some());
                receipt.reconcile(&data_root, &guard).unwrap();
                assert!(protection::PanelProtection::load(&data_root)
                    .unwrap()
                    .is_none());
                assert_eq!(sink.events().last().unwrap().phase, InstallPhase::Done);
            } else {
                assert!(result.is_err());
                assert!(!prefix_of(&data_root).join(MANIFEST_FILENAME).exists());
                assert!(receipt.reconcile(&data_root, &guard).is_err());
                assert!(protection::PanelProtection::load(&data_root)
                    .unwrap()
                    .is_some());
                assert!(!sink.events().iter().any(|e| e.phase == InstallPhase::Done));
            }
        }
    }

    // ---- 掩码与代理 ----

    #[test]
    fn strip_url_credentials_masks_userinfo_only() {
        assert_eq!(
            strip_url_credentials("proxy=http://alice:s3cret@host:8080/path"),
            "proxy=http://***@host:8080/path"
        );
        assert_eq!(
            strip_url_credentials("see https://example.com/a@b for details"),
            "see https://example.com/a@b for details"
        );
        assert_eq!(strip_url_credentials("no url here"), "no url here");
    }

    #[test]
    fn masker_also_removes_known_secret() {
        let masker = Masker::new(vec!["s3cret".to_string()]);
        assert_eq!(masker.apply("token=s3cret done"), "token=*** done");
        assert_eq!(
            masker.apply("http://alice:s3cret@host:1/x"),
            "http://***@host:1/x"
        );
    }

    #[test]
    fn proxy_forms_match_the_frozen_shape() {
        let plain = ProxyConfig::new(ProxyScheme::Http, "127.0.0.1:7890");
        assert_eq!(plain.url_without_credential(), "http://127.0.0.1:7890");
        assert_eq!(plain.masked(), "http://***@127.0.0.1:7890");
        assert!(plain.url_with_credential().is_none());
        assert!(plain.validate().is_ok());

        let socks = ProxyConfig::new(ProxyScheme::Socks5h, "127.0.0.1:1080")
            .with_credential("alice", "s3cret");
        assert_eq!(socks.url_without_credential(), "socks5h://127.0.0.1:1080");
        assert_eq!(
            socks.url_with_credential().as_deref(),
            Some("socks5h://alice:s3cret@127.0.0.1:1080")
        );
        assert!(socks.has_credential());
    }

    #[test]
    fn proxy_validation_rejects_empty_and_credential_hosts() {
        assert!(matches!(
            ProxyConfig::new(ProxyScheme::Http, "  ").validate(),
            Err(InstallError::BadProxy { .. })
        ));
        assert!(matches!(
            ProxyConfig::new(ProxyScheme::Http, "host:1\nx").validate(),
            Err(InstallError::BadProxy { .. })
        ));
        assert_eq!(ProxyScheme::parse("socks5"), Some(ProxyScheme::Socks5h));
        assert_eq!(ProxyScheme::parse("HTTP"), Some(ProxyScheme::Http));
        assert_eq!(ProxyScheme::parse("ftp"), None);
    }

    // ---- 临时 userconfig ----

    #[test]
    fn npm_cache_is_explicit_and_does_not_replace_user_home() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("real-user-home");
        let cache = root.path().join("custom-data/cache/npm");
        let runner = SystemNpmRunner::new(Some(home.clone()), cache.clone());
        let command = runner.base_command(Path::new("npm"), None);
        let value = |key: &str| {
            command
                .get_envs()
                .find(|(name, _)| *name == key)
                .and_then(|(_, value)| value)
                .map(std::ffi::OsStr::to_owned)
        };
        assert_eq!(value("npm_config_cache"), Some(cache.into_os_string()));
        #[cfg(unix)]
        assert_eq!(value("HOME"), Some(home.into_os_string()));
        #[cfg(windows)]
        assert_eq!(value("USERPROFILE"), Some(home.into_os_string()));
    }

    #[test]
    fn credential_proxy_never_reaches_the_command_line() {
        let dir = tempfile::tempdir().expect("temp");
        let runner = SystemNpmRunner::new(None, dir.path().join("cache/npm"));

        // 无凭据：argv 里是 `--proxy <scheme>://host:port>`，本来就不含凭据。
        let plain = ProxyConfig::new(ProxyScheme::Http, "host:8080");
        let (args, userconfig) = runner.proxy_arguments(&plain, dir.path()).expect("plain");
        assert_eq!(
            args,
            vec![
                std::ffi::OsString::from("--proxy"),
                std::ffi::OsString::from("http://host:8080"),
                std::ffi::OsString::from("--https-proxy"),
                std::ffi::OsString::from("http://host:8080"),
            ]
        );
        assert!(userconfig.is_none());

        // 含凭据：argv 只出现 `--userconfig <路径>`；用户名与口令都**不进** argv（`FZ-50`）。
        let secret =
            ProxyConfig::new(ProxyScheme::Socks5h, "host:1080").with_credential("alice", "s3cret");
        let (args, userconfig) = runner
            .proxy_arguments(&secret, dir.path())
            .expect("credential");
        let userconfig = userconfig.expect("含凭据必须改走临时 userconfig");
        let joined = args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(
            joined,
            format!("--userconfig {}", userconfig.path().display())
        );
        assert!(!joined.contains("s3cret"));
        assert!(!joined.contains("alice"));
        assert!(!joined.contains("--proxy"));
    }

    #[test]
    fn temp_userconfig_is_0600_and_removed_on_drop() {
        let dir = tempfile::tempdir().expect("temp");
        let proxy = ProxyConfig::new(ProxyScheme::Http, "host:8080").with_credential("a", "b");
        let path = {
            let config = TempUserconfig::create(dir.path(), &proxy).expect("create");
            let path = config.path().to_path_buf();
            let mode = std::fs::metadata(&path)
                .expect("metadata")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
            let content = std::fs::read_to_string(&path).expect("read");
            assert!(content.contains("proxy=http://a:b@host:8080"));
            assert!(content.contains("https-proxy=http://a:b@host:8080"));
            path
        };
        assert!(!path.exists(), "临时 npmrc 必须用完即删");
    }

    // ---- 离线安装 ----

    #[test]
    fn offline_install_lands_prefix_manifest_and_entry() {
        let root = tempfile::tempdir().expect("temp");
        let data_root = root.path().join("data-root");
        let archive = official_package(root.path(), "0.3.1");
        let node = root
            .path()
            .join(if cfg!(windows) { "node.exe" } else { "node" });
        write_executable(&node);
        let npm_path = root.path().join("npm");
        write_executable(&npm_path);
        let sink = RecordingProgressSink::default();
        let npm = FakeNpm::new(archive.clone());
        let probe = FixedVersionProbe {
            version: Some("0.3.1".to_string()),
        };

        let mut request = offline_request(prefix_of(&data_root), archive, npm_path.clone());
        request.node_path = Some(node.clone());
        let outcome = installer(
            &data_root,
            &npm,
            &sink,
            Some(root.path().to_path_buf()),
            &probe,
        )
        .install(&request)
        .expect("offline install");

        assert_eq!(outcome.package, OFFICIAL_PACKAGE);
        assert_eq!(outcome.version, "0.3.1");
        assert_eq!(outcome.source, InstallSourceKind::Offline);
        assert!(!outcome.scripts_enabled);
        assert_eq!(outcome.tarball_sha256.len(), 64);
        // 官方包不含依赖，离线导入同样要经 npm（离线模式）补齐，因此记录了 npm 路径。
        assert_eq!(outcome.npm_path, npm_path.to_string_lossy());
        assert_eq!(outcome.target, prefix_of(&data_root));
        assert_eq!(
            outcome.entry,
            data_root.join(super::super::MANAGED_ENTRY_RELATIVE)
        );

        let prefix = prefix_of(&data_root);
        assert!(prefix
            .join("node_modules/@bitkyc08/opencodex/package.json")
            .is_file());
        assert!(prefix
            .join("node_modules/@bitkyc08/opencodex/bin/ocx.js")
            .is_file());
        assert!(prefix.join(PROJECT_PACKAGE_FILENAME).is_file());

        let manifest: RuntimeManifest = serde_json::from_slice(
            &std::fs::read(prefix.join(MANIFEST_FILENAME)).expect("manifest"),
        )
        .expect("parse manifest");
        assert_eq!(manifest.package, OFFICIAL_PACKAGE);
        assert_eq!(manifest.version, "0.3.1");
        assert_eq!(manifest.source, InstallSourceKind::Offline);
        assert!(!manifest.scripts_enabled);
        assert_eq!(manifest.tarball_sha256, outcome.tarball_sha256);

        let entry = outcome.entry;
        let content = std::fs::read_to_string(&entry).expect("entry");
        assert!(content.starts_with("#!/bin/sh"));
        assert!(
            content.contains(&format!("'{}'", node.to_string_lossy())),
            "入口必须用绝对 node 路径：{content}"
        );
        let mode = std::fs::metadata(&entry)
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o755);

        // 临时区不能留下残渣。
        let leftovers: Vec<_> = std::fs::read_dir(prefix.parent().expect("runtime dir"))
            .expect("read dir")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".new-") || name.contains(".old-"))
            .collect();
        assert!(leftovers.is_empty(), "临时区未清理：{leftovers:?}");

        // 进度事件覆盖阶段顺序，且不落盘（这里只断言内存事件）。
        let phases: Vec<InstallPhase> = sink.events().into_iter().map(|e| e.phase).collect();
        assert!(phases.contains(&InstallPhase::Validating));
        assert!(phases.contains(&InstallPhase::Extracting));
        assert!(phases.contains(&InstallPhase::Activating));
        assert_eq!(phases.last(), Some(&InstallPhase::Done));
    }

    #[test]
    fn offline_install_rejects_bad_archive_and_keeps_existing_prefix() {
        let root = tempfile::tempdir().expect("temp");
        let data_root = root.path().join("data-root");
        let prefix = prefix_of(&data_root);
        let good = official_package(root.path(), "0.3.1");
        let npm_path = root.path().join("npm-good");
        write_executable(&npm_path);
        installer(
            &data_root,
            &FakeNpm::new(good.clone()),
            &NullProgressSink,
            Some(root.path().to_path_buf()),
            &FixedVersionProbe {
                version: Some("0.3.1".to_string()),
            },
        )
        .install(&offline_request(prefix.clone(), good, npm_path))
        .expect("initial install");
        std::fs::write(prefix.join("sentinel.txt"), b"keep me").expect("sentinel");
        let bad = root.path().join("opencodex-0.3.1.tgz");
        std::fs::write(&bad, b"not a gzip stream").expect("write");

        let sink = NullProgressSink;
        let npm = FakeNpm::new(official_package(root.path(), "0.3.1"));
        let probe = FixedVersionProbe {
            version: Some("0.3.1".to_string()),
        };
        let npm_path = root.path().join("npm");
        write_executable(&npm_path);
        let error = installer(
            &data_root,
            &npm,
            &sink,
            Some(root.path().to_path_buf()),
            &probe,
        )
        .install(&offline_request(prefix.clone(), bad, npm_path))
        .expect_err("bad archive must be rejected");
        assert_eq!(error, InstallError::Archive(ArchiveRejection::NotGzip));

        assert!(
            prefix.join("sentinel.txt").is_file(),
            "失败不得改动现有前缀"
        );
        assert!(data_root
            .join(super::super::MANAGED_ENTRY_RELATIVE)
            .exists());
    }

    #[test]
    fn offline_install_rejects_non_official_package_name() {
        let root = tempfile::tempdir().expect("temp");
        let data_root = root.path().join("data-root");
        let mut json = official_json("0.3.1");
        json["name"] = serde_json::json!("evil-package");
        let archive = build_tgz(
            root.path(),
            "bitkyc08-opencodex-0.3.1.tgz",
            json,
            &[("package/bin/ocx.js", b"#!/usr/bin/env node\n")],
        );
        let sink = NullProgressSink;
        let npm = FakeNpm::new(archive.clone());
        let probe = FixedVersionProbe {
            version: Some("0.3.1".to_string()),
        };
        let npm_path = root.path().join("npm");
        write_executable(&npm_path);
        let error = installer(
            &data_root,
            &npm,
            &sink,
            Some(root.path().to_path_buf()),
            &probe,
        )
        .install(&offline_request(prefix_of(&data_root), archive, npm_path))
        .expect_err("非官方包必须拒绝");
        assert!(matches!(error, InstallError::Archive(_)));
        assert!(!prefix_of(&data_root).exists());
    }

    /// 回归：稳定入口必须指向**最终**前缀，不能指向 `<前缀>.new-<随机>`。
    /// 真实链路里这条写错会让装好的入口直接 `MODULE_NOT_FOUND`。
    #[test]
    fn stable_entry_points_at_the_final_prefix_not_the_temporary_one() {
        let root = tempfile::tempdir().expect("temp");
        let data_root = root.path().join("data-root");
        let archive = official_package(root.path(), "0.3.1");
        let sink = NullProgressSink;
        let npm = FakeNpm::new(archive.clone());
        let probe = FixedVersionProbe {
            version: Some("0.3.1".to_string()),
        };
        let npm_path = root.path().join("npm");
        write_executable(&npm_path);
        let node = root
            .path()
            .join(if cfg!(windows) { "node.exe" } else { "node" });
        write_executable(&node);

        let mut request = offline_request(prefix_of(&data_root), archive, npm_path);
        request.node_path = Some(node.clone());
        let outcome = installer(
            &data_root,
            &npm,
            &sink,
            Some(root.path().to_path_buf()),
            &probe,
        )
        .install(&request)
        .expect("install");

        let content = std::fs::read_to_string(&outcome.entry).expect("entry");
        assert!(
            content.contains(&format!(
                "{}/node_modules/@bitkyc08/opencodex/bin/ocx.js",
                outcome.target.display()
            )),
            "入口必须指向最终前缀：{content}"
        );
        assert!(!content.contains(".new-"), "入口不得引用临时区：{content}");
    }

    #[test]
    fn successful_install_replaces_previous_prefix() {
        let root = tempfile::tempdir().expect("temp");
        let data_root = root.path().join("data-root");
        let prefix = prefix_of(&data_root);
        let archive = official_package(root.path(), "0.3.1");
        let sink = NullProgressSink;
        let npm = FakeNpm::new(archive.clone());
        let probe = FixedVersionProbe {
            version: Some("0.3.1".to_string()),
        };
        let npm_path = root.path().join("npm");
        write_executable(&npm_path);
        installer(
            &data_root,
            &npm,
            &sink,
            Some(root.path().to_path_buf()),
            &probe,
        )
        .install(&offline_request(prefix.clone(), archive, npm_path))
        .expect("initial install");

        std::fs::write(prefix.join("stale.txt"), b"old").expect("stale");
        let archive = official_package(root.path(), "0.3.1");
        let npm_path = root.path().join("npm-second");
        write_executable(&npm_path);
        installer(
            &data_root,
            &npm,
            &sink,
            Some(root.path().to_path_buf()),
            &probe,
        )
        .install(&offline_request(prefix.clone(), archive, npm_path))
        .expect("reinstall");

        assert!(
            !prefix.join("stale.txt").exists(),
            "原子替换后旧前缀内容不应残留"
        );
        assert!(prefix.join(MANIFEST_FILENAME).is_file());
    }

    #[test]
    fn rejects_nonempty_unmanaged_prefix_without_replacing_it() {
        let root = tempfile::tempdir().expect("temp");
        let data_root = root.path().join("data-root");
        let prefix = prefix_of(&data_root);
        std::fs::create_dir_all(&prefix).expect("mkdir prefix");
        std::fs::write(prefix.join("user-file.txt"), b"keep").expect("user file");
        let archive = official_package(root.path(), "0.3.1");
        let npm_path = root.path().join("npm");
        write_executable(&npm_path);
        let error = installer(
            &data_root,
            &FakeNpm::new(archive.clone()),
            &NullProgressSink,
            Some(root.path().to_path_buf()),
            &FixedVersionProbe {
                version: Some("0.3.1".into()),
            },
        )
        .install(&offline_request(prefix.clone(), archive, npm_path))
        .expect_err("unmanaged non-empty prefix must be rejected");
        assert_eq!(error.code(), "filesystem");
        assert_eq!(
            std::fs::read(prefix.join("user-file.txt")).unwrap(),
            b"keep"
        );
    }

    #[test]
    fn failed_launcher_activation_restores_previous_managed_prefix() {
        let root = tempfile::tempdir().expect("temp");
        let data_root = root.path().join("data-root");
        let prefix = prefix_of(&data_root);
        let archive = official_package(root.path(), "0.3.1");
        let npm_path = root.path().join("npm");
        write_executable(&npm_path);
        let sink = NullProgressSink;
        let npm = FakeNpm::new(archive.clone());
        let probe = FixedVersionProbe {
            version: Some("0.3.1".into()),
        };
        installer(
            &data_root,
            &npm,
            &sink,
            Some(root.path().to_path_buf()),
            &probe,
        )
        .install(&offline_request(
            prefix.clone(),
            archive.clone(),
            npm_path.clone(),
        ))
        .expect("initial install");
        std::fs::write(prefix.join("old-sentinel"), b"old").unwrap();
        let entry_parent = data_root.join("runtime/bin");
        let entry = entry_parent.join(if cfg!(windows) { "ocx.cmd" } else { "ocx" });
        std::fs::remove_file(&entry).unwrap();
        std::fs::remove_file(crate::infrastructure::locking::lock_path_for(&entry)).unwrap();
        std::fs::remove_dir(&entry_parent).unwrap();
        std::fs::write(&entry_parent, b"blocked launcher parent").unwrap();

        let error = installer(
            &data_root,
            &npm,
            &sink,
            Some(root.path().to_path_buf()),
            &probe,
        )
        .install(&offline_request(prefix.clone(), archive, npm_path))
        .expect_err("launcher activation failure must fail");
        assert_eq!(error.code(), "filesystem");
        assert_eq!(std::fs::read(prefix.join("old-sentinel")).unwrap(), b"old");
        assert!(prefix.join(MANIFEST_FILENAME).is_file());
    }

    #[cfg(unix)]
    #[test]
    fn real_version_probe_rejects_nonzero_exit_even_when_stdout_has_version() {
        let root = tempfile::tempdir().unwrap();
        let script = root.path().join("probe.sh");
        std::fs::write(&script, b"#!/bin/sh\necho 2.77.0\nexit 7\n").unwrap();
        let mut mode = std::fs::metadata(&script).unwrap().permissions();
        mode.set_mode(0o755);
        std::fs::set_permissions(&script, mode).unwrap();
        assert_eq!(
            RealVersionProbe::default().probe(Some(Path::new("/bin/sh")), &script),
            None
        );
    }

    #[test]
    fn source_record_failure_restores_exact_package_launcher_and_record() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        let archive = official_package(root.path(), "0.3.1");
        let npm = FakeNpm::new(archive.clone());
        let npm_path = root.path().join("npm");
        write_executable(&npm_path);
        let probe = FixedVersionProbe {
            version: Some("0.3.1".into()),
        };
        let request = offline_request(prefix_of(&data), archive, npm_path);
        let first = installer(
            &data,
            &npm,
            &NullProgressSink,
            Some(root.path().to_path_buf()),
            &probe,
        )
        .install(&request)
        .unwrap();
        std::fs::write(first.target.join("old-sentinel"), b"old").unwrap();
        let entry_before = std::fs::read(&first.entry).unwrap();
        let record = super::super::RuntimeStore::new(&data);
        let before = std::fs::read(record.path()).unwrap();
        let dir = record.path().parent().unwrap();
        let permissions = std::fs::metadata(dir).unwrap().permissions();
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o500)).unwrap();
        // Prove the filesystem fault is active, not a mocked success response.
        assert!(atomic_write(&dir.join("probe"), b"denied", 0o600).is_err());
        let result = installer(
            &data,
            &npm,
            &NullProgressSink,
            Some(root.path().to_path_buf()),
            &probe,
        )
        .install(&request);
        std::fs::set_permissions(dir, permissions).unwrap();
        assert!(result.is_err());
        assert_eq!(
            std::fs::read(first.target.join("old-sentinel")).unwrap(),
            b"old"
        );
        assert_eq!(std::fs::read(&first.entry).unwrap(), entry_before);
        assert_eq!(std::fs::read(record.path()).unwrap(), before);
        let success = installer(
            &data,
            &npm,
            &NullProgressSink,
            Some(root.path().to_path_buf()),
            &probe,
        )
        .install(&request)
        .unwrap();
        assert_eq!(
            super::super::RuntimeStore::new(&data)
                .load()
                .installed_prefix(&data),
            success.target
        );
    }

    #[test]
    fn rejected_link_target_creates_no_parent_directories() {
        let root = tempfile::tempdir().unwrap();
        let external = root.path().join("outside");
        std::fs::create_dir(&external).unwrap();
        let link = root.path().join("alias");
        std::os::unix::fs::symlink(&external, &link).unwrap();
        let archive = official_package(root.path(), "0.3.1");
        let npm = FakeNpm::new(archive.clone());
        let request = offline_request(
            link.join("new-parent/target"),
            archive,
            root.path().join("npm"),
        );
        let result = installer(
            &root.path().join("data"),
            &npm,
            &NullProgressSink,
            Some(root.path().to_path_buf()),
            &FixedVersionProbe {
                version: Some("0.3.1".into()),
            },
        )
        .install(&request);
        assert!(result.is_err());
        assert!(!external.join("new-parent").exists());
    }

    #[test]
    fn install_target_rejections_surface_system_protection() {
        let root = tempfile::tempdir().expect("temp");
        let data_root = root.path().join("data-root");
        let archive = official_package(root.path(), "0.3.1");
        let sink = NullProgressSink;
        let npm = FakeNpm::new(archive.clone());
        let probe = FixedVersionProbe {
            version: Some("0.3.1".to_string()),
        };
        let npm_path = root.path().join("npm");
        write_executable(&npm_path);
        let error = installer(
            &data_root,
            &npm,
            &sink,
            Some(root.path().to_path_buf()),
            &probe,
        )
        .install(&offline_request(
            PathBuf::from("/usr/lib/opencodex"),
            archive,
            npm_path,
        ))
        .expect_err("系统保护目录必须拒绝");
        assert_eq!(error, InstallError::Target(PathRejection::SystemProtected));
        assert_eq!(error.code(), "system_protected");
    }

    // ---- 联网安装 ----

    #[test]
    fn registry_install_uses_npm_and_records_provenance() {
        let root = tempfile::tempdir().expect("temp");
        let data_root = root.path().join("data-root");
        let archive = official_package(root.path(), "0.3.1");
        let npm_path = root.path().join("npm");
        write_executable(&npm_path);
        let sink = RecordingProgressSink::default();
        let npm = FakeNpm::new(archive);
        let probe = FixedVersionProbe {
            version: Some("0.3.1".to_string()),
        };

        let outcome = installer(
            &data_root,
            &npm,
            &sink,
            Some(root.path().to_path_buf()),
            &probe,
        )
        .install(&registry_request(
            prefix_of(&data_root),
            DEFAULT_VERSION,
            &npm_path,
        ))
        .expect("registry install");

        assert_eq!(outcome.version, "0.3.1");
        assert_eq!(outcome.source, InstallSourceKind::Registry);
        assert_eq!(outcome.npm_path, npm_path.to_string_lossy());
        assert!(!outcome.scripts_enabled);
        assert!(!outcome.proxy_used);
        assert_eq!(
            npm.calls(),
            vec![false],
            "默认必须以 --ignore-scripts 跑一次"
        );

        let manifest: RuntimeManifest = serde_json::from_slice(
            &std::fs::read(prefix_of(&data_root).join(MANIFEST_FILENAME)).expect("manifest"),
        )
        .expect("parse manifest");
        assert_eq!(manifest.source, InstallSourceKind::Registry);
        assert_eq!(manifest.npm_path, npm_path.to_string_lossy());
    }

    #[test]
    fn registry_install_requires_npm_path() {
        let root = tempfile::tempdir().expect("temp");
        let data_root = root.path().join("data-root");
        let archive = official_package(root.path(), "0.3.1");
        let sink = NullProgressSink;
        let npm = FakeNpm::new(archive);
        let probe = FixedVersionProbe {
            version: Some("0.3.1".to_string()),
        };
        let mut request = registry_request(
            prefix_of(&data_root),
            DEFAULT_VERSION,
            Path::new("/usr/bin/npm"),
        );
        request.npm_path = None;
        let error = installer(
            &data_root,
            &npm,
            &sink,
            Some(root.path().to_path_buf()),
            &probe,
        )
        .install(&request)
        .expect_err("缺少 npm 必须阻断");
        assert_eq!(error, InstallError::NpmMissing);
    }

    #[test]
    fn scripts_required_then_retried_only_after_explicit_consent() {
        let root = tempfile::tempdir().expect("temp");
        let data_root = root.path().join("data-root");
        let archive = official_package(root.path(), "0.3.1");
        let npm_path = root.path().join("npm");
        write_executable(&npm_path);
        let sink = RecordingProgressSink::default();
        let npm = FakeNpm {
            tarball: archive.clone(),
            require_scripts: true,
            calls: Mutex::new(Vec::new()),
        };

        let probe = FixedVersionProbe {
            version: Some("0.3.1".to_string()),
        };
        // 未确认：失败且不改动来源。
        let error = installer(
            &data_root,
            &npm,
            &sink,
            Some(root.path().to_path_buf()),
            &probe,
        )
        .install(&registry_request(
            prefix_of(&data_root),
            DEFAULT_VERSION,
            &npm_path,
        ))
        .expect_err("未确认时必须失败");
        assert_eq!(error, InstallError::ScriptsRequired);
        assert!(!prefix_of(&data_root).exists());
        assert_eq!(npm.calls(), vec![false]);

        // 确认后：带脚本重跑一次并成功。
        let mut request = registry_request(prefix_of(&data_root), DEFAULT_VERSION, &npm_path);
        request.allow_scripts = true;
        let outcome = installer(
            &data_root,
            &npm,
            &sink,
            Some(root.path().to_path_buf()),
            &probe,
        )
        .install(&request)
        .expect("确认后应成功");
        assert!(outcome.scripts_enabled);
        // 两次尝试累积：首次拒绝的 false，第二次「先 false 再带脚本 true」。
        assert_eq!(npm.calls(), vec![false, false, true]);
        let manifest: RuntimeManifest = serde_json::from_slice(
            &std::fs::read(prefix_of(&data_root).join(MANIFEST_FILENAME)).expect("manifest"),
        )
        .expect("parse manifest");
        assert!(manifest.scripts_enabled);
    }

    #[test]
    fn registry_install_rejects_explicit_version_mismatch() {
        let root = tempfile::tempdir().expect("temp");
        let data_root = root.path().join("data-root");
        let archive = official_package(root.path(), "0.3.1");
        let npm_path = root.path().join("npm");
        write_executable(&npm_path);
        let sink = NullProgressSink;
        let npm = FakeNpm::new(archive);
        let probe = FixedVersionProbe {
            version: Some("0.3.1".to_string()),
        };
        let error = installer(
            &data_root,
            &npm,
            &sink,
            Some(root.path().to_path_buf()),
            &probe,
        )
        .install(&registry_request(prefix_of(&data_root), "9.9.9", &npm_path))
        .expect_err("显式版本不符必须失败");
        assert!(matches!(error, InstallError::VersionMismatch { .. }));
        assert!(!prefix_of(&data_root).exists());
    }

    #[test]
    fn cancel_before_start_leaves_no_trace() {
        let root = tempfile::tempdir().expect("temp");
        let data_root = root.path().join("data-root");
        let archive = official_package(root.path(), "0.3.1");
        let sink = NullProgressSink;
        let npm = FakeNpm::new(archive.clone());
        let probe = FixedVersionProbe {
            version: Some("0.3.1".to_string()),
        };
        let npm_path = root.path().join("npm");
        write_executable(&npm_path);
        let target = installer(
            &data_root,
            &npm,
            &sink,
            Some(root.path().to_path_buf()),
            &probe,
        );
        target.cancel.cancel();
        let error = target
            .install(&offline_request(prefix_of(&data_root), archive, npm_path))
            .expect_err("已取消必须直接失败");
        assert_eq!(error, InstallError::Cancelled);
        assert!(!prefix_of(&data_root).exists());
    }

    // ---- 校验与结果 ----

    #[test]
    fn verify_package_rejects_name_and_version_and_missing_bin() {
        let root = tempfile::tempdir().expect("temp");
        let prefix = root.path().join("prefix");
        let package_root = prefix.join(PACKAGE_SUBPATH);
        std::fs::create_dir_all(package_root.join("bin")).expect("mkdir");
        let probe = FixedVersionProbe {
            version: Some("0.3.1".to_string()),
        };

        let write_json = |value: serde_json::Value| {
            std::fs::write(
                package_root.join("package.json"),
                serde_json::to_vec(&value).expect("serialize"),
            )
            .expect("write");
        };

        write_json(
            serde_json::json!({"name": "other", "version": "0.3.1", "bin": {"ocx": "bin/ocx.js"}}),
        );
        assert!(matches!(
            verify_package(&prefix, None, &probe, None),
            Err(InstallError::PackageNameMismatch { .. })
        ));

        std::fs::write(package_root.join("bin/ocx.js"), b"#!/bin/sh\n").expect("bin");
        std::fs::set_permissions(
            package_root.join("bin/ocx.js"),
            std::fs::Permissions::from_mode(0o755),
        )
        .expect("chmod");
        let probe = FixedVersionProbe {
            version: Some("0.3.1".to_string()),
        };
        write_json(official_json("0.3.1"));
        assert!(matches!(
            verify_package(&prefix, Some("9.9.9"), &probe, None),
            Err(InstallError::VersionMismatch { .. })
        ));
        let verified = verify_package(&prefix, Some("0.3.1"), &probe, None).expect("ok");
        assert_eq!(verified.bin_entry, "bin/ocx.js");
        // 版本以**探针实际读到的**为准，不是 package.json 里的自述。
        assert_eq!(verified.version, "0.3.1");

        std::fs::set_permissions(
            package_root.join("bin/ocx.js"),
            std::fs::Permissions::from_mode(0o644),
        )
        .expect("chmod");
        // 入口不可执行：直接判为「需要安装脚本」，连探针都不必跑。
        assert_eq!(
            verify_package(&prefix, None, &probe, None).unwrap_err(),
            InstallError::ScriptsRequired
        );
    }

    /// 真实世界的官方包形态：入口文件存在且可执行，但依赖未装好时**跑不起来**。
    /// 只检查文件会把这种前缀判成装好；必须靠「版本可读」探针拦下来（`FZ-47`）。
    #[test]
    fn unrunnable_entry_requires_scripts_and_is_retried_after_consent() {
        let root = tempfile::tempdir().expect("temp");
        let data_root = root.path().join("data-root");
        let archive = official_package(root.path(), "0.3.1");
        let npm_path = root.path().join("npm");
        write_executable(&npm_path);
        let sink = RecordingProgressSink::default();
        let npm = FakeNpm::new(archive.clone());
        let probe = GatedProbe::new();

        let error = installer(
            &data_root,
            &npm,
            &sink,
            Some(root.path().to_path_buf()),
            &probe,
        )
        .install(&registry_request(
            prefix_of(&data_root),
            DEFAULT_VERSION,
            &npm_path,
        ))
        .expect_err("跑不起来的前缀必须被判为需要脚本");
        assert_eq!(error, InstallError::ScriptsRequired);
        assert!(!prefix_of(&data_root).exists(), "失败不得留下半成品");
        assert_eq!(npm.calls(), vec![false]);

        // 第二次安装用「从第二次起就能读到版本」的探针，模拟脚本跑过之后入口可用的形态。
        let probe2 = GatedProbe {
            calls: Mutex::new(0),
        };
        let mut request = registry_request(prefix_of(&data_root), DEFAULT_VERSION, &npm_path);
        request.allow_scripts = true;
        let outcome = installer(
            &data_root,
            &npm,
            &sink,
            Some(root.path().to_path_buf()),
            &probe2,
        )
        .install(&request)
        .expect("确认后应成功");
        assert!(outcome.scripts_enabled);
        assert_eq!(outcome.version, "0.3.1");
        assert_eq!(npm.calls(), vec![false, false, true]);
    }

    #[test]
    fn extract_semver_reads_the_first_version_token() {
        assert_eq!(
            extract_semver("opencodex 2.50.0").as_deref(),
            Some("2.50.0")
        );
        assert_eq!(
            extract_semver("v1.2.3 (build 99)").as_deref(),
            Some("1.2.3")
        );
        assert_eq!(extract_semver("no version here"), None);
        assert_eq!(extract_semver("2.5"), None);
        assert_eq!(extract_semver(""), None);
    }

    #[test]
    fn version_probe_preserves_prerelease_and_build_identity() {
        for version in [
            "2.97.0-post021.ownerquery.1",
            "0.166.0-alpha.6",
            "2.97.0-post021.ownerquery.1+build.01",
            "2.97.0+build.01",
        ] {
            assert_eq!(
                extract_semver(&format!("opencodex {version}\n")).as_deref(),
                Some(version),
                "a local prerelease must never be reported as its stable base"
            );
        }
    }

    #[test]
    fn version_probe_never_accepts_a_truncated_or_malformed_version() {
        for text in [
            "2.97.0.1",
            "2.97.0-",
            "2.97.0-post021..1",
            "2.97.0-01",
            "02.97.0",
            "2.97.0+",
            "2.97.0+build..1",
            "2.97.0-post021_owner",
        ] {
            assert_eq!(extract_semver(text), None, "{text}");
        }
    }

    #[test]
    fn npm_reason_prefers_the_error_line() {
        let tail = vec![
            "npm http fetch GET 200".to_string(),
            "npm error code ENOTCACHED".to_string(),
            "npm error request to registry failed".to_string(),
        ];
        assert_eq!(npm_reason(&tail, "fallback"), "npm error code ENOTCACHED");
        assert_eq!(npm_reason(&[], "fallback"), "fallback");
    }

    #[test]
    fn normalize_bin_strips_prefix_and_rejects_escapes() {
        assert_eq!(normalize_bin("./bin/ocx.mjs"), "bin/ocx.mjs");
        assert_eq!(normalize_bin("bin/ocx.js"), "bin/ocx.js");
        assert_eq!(normalize_bin("/etc/passwd"), "");
        assert_eq!(normalize_bin("../evil"), "");
        assert_eq!(normalize_bin("  "), "");
    }

    #[test]
    fn entry_script_falls_back_to_env_node_without_recorded_node() {
        let script =
            Path::new("/data/runtime/opencodex/node_modules/@bitkyc08/opencodex/bin/ocx.mjs");
        let with_node = entry_script(Some(Path::new("/usr/local/bin/node")), script);
        assert!(with_node.contains("exec '/usr/local/bin/node'"));
        let without = entry_script(None, script);
        assert!(without.contains("exec env node"));
        assert!(without.contains("bin/ocx.mjs"));
    }

    #[test]
    fn outcome_history_entry_and_restart_flag() {
        let outcome = InstallOutcome {
            package: OFFICIAL_PACKAGE.to_string(),
            version: "0.3.1".to_string(),
            target: PathBuf::from("/data/runtime/opencodex"),
            entry: PathBuf::from("/data/runtime/bin/ocx"),
            tarball_sha256: "a".repeat(64),
            source: InstallSourceKind::Offline,
            scripts_enabled: false,
            npm_path: String::new(),
            installed_at: "2026-09-25T00:00:00Z".to_string(),
            proxy_used: false,
        };
        let entry = outcome.history_entry("succeeded", None);
        assert_eq!(entry.action, "install");
        assert_eq!(entry.result, "succeeded");
        assert_eq!(entry.package, OFFICIAL_PACKAGE);
        assert_eq!(entry.version, "0.3.1");
        assert_eq!(entry.target, "/data/runtime/opencodex");
        assert!(!outcome.restart_required(false));
        assert!(outcome.restart_required(true));
    }

    #[test]
    fn install_error_maps_to_stable_codes() {
        assert_eq!(InstallError::NpmMissing.code(), "npm_missing");
        assert_eq!(InstallError::ScriptsRequired.code(), "scripts_required");
        assert_eq!(InstallError::Cancelled.code(), "cancelled");
        assert_eq!(
            InstallError::Target(PathRejection::NotWritable).code(),
            "not_writable"
        );
        assert_eq!(InstallError::Locked.code(), "prefix_locked");
        let app: AppError = InstallError::ScriptsRequired.into();
        assert!(matches!(app, AppError::RuntimeManaged { .. }));
        assert!(app.to_string().contains("scripts_required"));
    }

    fn write_executable(path: &Path) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("mkdir fixture");
        }
        std::fs::write(path, b"#!/bin/sh\nexit 0\n").expect("write fixture");
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    struct ConfigDriftProbe {
        prefix: PathBuf,
        config: PathBuf,
        drift: bool,
    }
    impl VersionProbe for ConfigDriftProbe {
        fn probe(&self, _node: Option<&Path>, script: &Path) -> Option<String> {
            if self.drift && script.starts_with(&self.prefix) {
                std::fs::write(&self.config, b"external write ignores configuration locks")
                    .unwrap();
            }
            Some("0.3.1".into())
        }
    }

    #[test]
    fn native_config_protection_is_required_before_program_swap_and_rechecked_before_source_commit()
    {
        use crate::modules::model_config::native_config_backup;
        for case in ["ok", "backup-blocked", "drift"] {
            #[cfg(target_os = "macos")]
            let root = tempfile::Builder::new()
                .prefix("ocxd-config-backup-")
                .tempdir_in(crate::infrastructure::platform::home_dir().unwrap())
                .unwrap();
            #[cfg(not(target_os = "macos"))]
            let root = tempfile::tempdir().unwrap();
            let base = root.path().canonicalize().unwrap();
            let data = base.join("desktop");
            let home = base.join("home");
            std::fs::create_dir_all(data.join("manager-state")).unwrap();
            std::fs::create_dir(&home).unwrap();
            let prefix = prefix_of(&data);
            let archive = official_package(&base, "0.3.0");
            let npm = FakeNpm::new(archive.clone());
            let npm_path = base.join("npm");
            write_executable(&npm_path);
            let sink = RecordingProgressSink::default();
            let probe = FixedVersionProbe {
                version: Some("0.3.0".into()),
            };
            installer(&data, &npm, &sink, Some(base.clone()), &probe)
                .install(&offline_request(prefix.clone(), archive, npm_path.clone()))
                .unwrap();
            let old_record = std::fs::read(super::super::RuntimeStore::new(&data).path()).unwrap();
            let old_package =
                std::fs::read(prefix.join(PACKAGE_SUBPATH).join("package.json")).unwrap();
            let original = br#"{ "port":41234, "providers":{}, "apiKey":"fixture-only" }"#;
            let config = home.join("config.json");
            std::fs::write(&config, original).unwrap();
            if case == "backup-blocked" {
                std::fs::write(data.join("backups"), b"foreign backup obstacle").unwrap();
            }
            let archive = official_package(&base, "0.3.1");
            let npm = FakeNpm::new(archive.clone());
            let probe = ConfigDriftProbe {
                prefix: prefix.clone(),
                config: config.clone(),
                drift: case == "drift",
            };
            let mut next = installer(&data, &npm, &sink, Some(base.clone()), &probe);
            next.config_backup = Some(native_config_backup::UpgradeRequest {
                home: home.clone(),
                program_source: None,
            });
            let result = next.install(&offline_request(prefix.clone(), archive, npm_path));
            if case == "ok" {
                result.unwrap();
                assert_eq!(std::fs::read(&config).unwrap(), original);
            } else {
                let error = result.unwrap_err();
                assert_eq!(
                    error.code(),
                    if case == "drift" {
                        "native_config_backup_stale"
                    } else {
                        "native_config_backup_failed"
                    }
                );
                assert!(error.message().contains(if case == "drift" {
                    "配置在更新期间发生变化"
                } else {
                    "完整配置备份未能核验"
                }));
                assert_eq!(
                    std::fs::read(super::super::RuntimeStore::new(&data).path()).unwrap(),
                    old_record
                );
                assert_eq!(
                    std::fs::read(prefix.join(PACKAGE_SUBPATH).join("package.json")).unwrap(),
                    old_package
                );
                if case == "backup-blocked" {
                    assert_eq!(std::fs::read(&config).unwrap(), original);
                } else {
                    assert_eq!(
                        std::fs::read(&config).unwrap(),
                        b"external write ignores configuration locks"
                    );
                }
            }
            if case != "backup-blocked" {
                let records = crate::modules::backup::safety::scan(&data.join("backups")).unwrap();
                assert_eq!(records.len(), 1);
                assert_eq!(
                    std::fs::read(records[0].directory.join("config.json")).unwrap(),
                    original
                );
                assert_eq!(
                    crate::modules::model_config::native_config_backup::count_upgrades(&data)
                        .unwrap(),
                    1
                );
            }
        }
    }
}

#[cfg(test)]
mod diagnostics_tests {
    use super::*;

    #[test]
    fn npm_failure_detail_survives_the_app_error_payload() {
        let error = InstallError::NpmFailed {
            exit_code: 1,
            detail: "npm pack：native error；日志：D:\\My App\\npm.log".into(),
        };
        let payload = serde_json::to_value(AppError::from(error)).unwrap();
        assert_eq!(payload["code"], 14);
        let message = payload["message"].as_str().unwrap();
        assert!(message.contains("npm pack：native error"));
        assert!(message.contains("D:\\My App\\npm.log"));
    }

    #[test]
    fn non_utf8_output_does_not_discard_the_rest_of_the_stream() {
        let (sender, receiver) = std::sync::mpsc::channel();
        spawn_line_reader(
            std::io::Cursor::new(b"\xff native error\nnpm error code EPERM\n".to_vec()),
            "stderr",
            sender,
        );
        let lines = receiver.into_iter().collect::<Vec<_>>();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].1.contains("native error"));
        assert_eq!(lines[1], ("stderr", "npm error code EPERM".into()));
    }

    #[test]
    fn command_log_preserves_both_streams_context_and_exit_while_masking_secrets() {
        let root = tempfile::tempdir().unwrap();
        #[cfg(windows)]
        let mut command = {
            let mut command = Command::new(
                std::env::var_os("COMSPEC")
                    .unwrap_or_else(|| "C:\\Windows\\System32\\cmd.exe".into()),
            );
            command.args([
                "/d",
                "/c",
                "echo https://name:secret@proxy.test && echo npm error code EPERM 1>&2 & exit /b 7",
            ]);
            command
        };
        #[cfg(not(windows))]
        let mut command = {
            let mut command = Command::new("/bin/sh");
            command.args([
                "-c",
                "echo https://name:secret@proxy.test; echo 'npm error code EPERM' >&2; exit 7",
            ]);
            command
        };
        command
            .env_clear()
            .env("INSTALL_FIXTURE", "allowed context")
            .current_dir(root.path())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null());
        let sink = RecordingProgressSink::default();
        let (exit, tail, log) = run_streaming(
            command,
            &sink,
            &CancelFlag::new(),
            InstallPhase::Downloading,
            (5, 20),
            &Masker::new(vec!["secret".into()]),
            root.path(),
        )
        .unwrap();
        assert_eq!(exit, 7);
        assert!(npm_reason(&tail, "").contains("EPERM"));
        let saved = std::fs::read_to_string(log).unwrap();
        assert!(saved.contains("[stdout] https://***@proxy.test"));
        assert!(saved.contains("[stderr] npm error code EPERM"));
        assert!(saved.contains("workingDirectory") && saved.contains("allowed context"));
        assert!(saved.contains("exitCode=7"));
        assert!(!saved.contains("secret") && !sink.lines().join("\n").contains("secret"));
    }
}

#[cfg(test)]
mod bounded_probe_tests {
    use super::*;
    fn node() -> PathBuf {
        std::env::var_os("OPENCODEX_TEST_NODE")
            .map(PathBuf::from)
            .or_else(|| crate::infrastructure::discovery_paths::default_paths().map(|p| p.node))
            .filter(|p| p.is_file())
            .expect("native probe regression requires an installed Node")
    }
    #[test]
    fn real_probe_bounds_large_output_and_inherited_pipes() {
        let root = tempfile::tempdir().unwrap();
        let script = root.path().join("probe.cjs");
        let node = node();
        let probe = RealVersionProbe {
            timeout: Duration::from_secs(2),
        };
        for (case, text) in [
            ("oversized stdout", "console.log('2.77.0');process.stdout.write('x'.repeat(128*1024));"),
            ("inherited stdout", "require('child_process').spawn(process.execPath,['-e','process.stdout.write(\"child\");setTimeout(()=>{},30000)'],{detached:process.platform==='win32',stdio:['ignore','inherit','ignore']}).unref();console.log('2.77.0');setTimeout(()=>process.exit(0),500);"),
        ] {
            std::fs::write(&script,text).unwrap();let started=Instant::now();
            let result = probe.probe(Some(&node),&script);
            assert!(result.is_none(), "{case} returned {result:?}");assert!(started.elapsed()<Duration::from_secs(8), "{case} exceeded deadline");
        }
        std::fs::write(&script, "console.log('2.77.0')").unwrap();
        assert_eq!(probe.probe(Some(&node), &script).as_deref(), Some("2.77.0"));
    }
}

#[cfg(all(test, windows))]
mod activation_handle_tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    #[test]
    fn staging_activation_waits_for_a_longer_shared_handle_without_deleting_the_target() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("staged");
        let target = root.path().join("installed");
        std::fs::create_dir(&source).unwrap();
        std::fs::write(source.join(MANIFEST_FILENAME), b"verified-manifest").unwrap();
        std::fs::write(source.join("retained"), b"exact payload").unwrap();
        let handle = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(0x0200_0000)
            .share_mode(0x1 | 0x2)
            .open(&source)
            .unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(2600));
            drop(handle)
        });
        let started = Instant::now();
        activate_staged_prefix(&source, &target, b"verified-manifest").unwrap();
        release.join().unwrap();
        assert!(started.elapsed() >= Duration::from_millis(2500));
        assert!(!source.exists());
        assert_eq!(
            std::fs::read(target.join("retained")).unwrap(),
            b"exact payload"
        );
    }
    #[test]
    fn staging_retry_rejects_a_changed_manifest_and_never_replaces_a_new_target() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("staged");
        let target = root.path().join("installed");
        std::fs::create_dir(&source).unwrap();
        std::fs::write(source.join(MANIFEST_FILENAME), b"changed").unwrap();
        assert!(activate_staged_prefix(&source, &target, b"verified").is_err());
        assert!(!target.exists());
        std::fs::write(source.join(MANIFEST_FILENAME), b"verified").unwrap();
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("external"), b"do not overwrite").unwrap();
        assert_eq!(
            activate_staged_prefix(&source, &target, b"verified")
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::AlreadyExists
        );
        assert_eq!(
            std::fs::read(target.join("external")).unwrap(),
            b"do not overwrite"
        );
        assert!(source.exists());
    }
}

// Recovery intent is backend-owned; only its preview/status crosses IPC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum RecoveryServiceState {
    Stopped,
    Owned { identity: String },
    Unknown,
}

/// Process boundary must reject reused PIDs and foreign user/service ownership.
pub trait RecoveryServiceBoundary {
    fn snapshot(&self) -> Result<RecoveryServiceState, InstallError>;
    fn stop_owned(&self, identity: &str) -> Result<(), InstallError>;
}

/// Digest must come from pinned distribution metadata, not just a matching name.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeRecoverySource {
    pub archive: PathBuf,
    pub expected_sha256: String,
    pub expected_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeRecoveryPreview {
    pub operation_id: String,
    pub installation_root: PathBuf,
    pub prefix: PathBuf,
    pub entry: PathBuf,
    pub desktop_root: PathBuf,
    pub retained_prefix: PathBuf,
    pub metadata_backup: PathBuf,
    pub package_version: Option<String>,
    pub manifest_version: Option<String>,
    pub source_version: Option<String>,
    pub consistency: String,
    pub package_tree_sha256: String,
    pub entry_sha256: Option<String>,
    pub source_record_sha256: Option<String>,
    pub selected_archive: PathBuf,
    pub selected_sha256: String,
    pub selected_version: String,
    pub service: RecoveryServiceState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RuntimeRecoveryPhase {
    Prepared,
    Applying,
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeRecoveryStatus {
    pub preview: RuntimeRecoveryPreview,
    pub phase: RuntimeRecoveryPhase,
    pub restart_required: bool,
    pub detail: Option<String>,
}

/// Not deserializable from IPC. Reopening an applying journal does not pretend
/// cancellation or rollback succeeded. The worker owns the shared install lease.
#[derive(Debug, Clone)]
pub struct RuntimeRecoveryOperation {
    preview: RuntimeRecoveryPreview,
    source: RuntimeRecoverySource,
    entry_before: Option<Vec<u8>>,
    record_before: Option<Vec<u8>>,
    node: PathBuf,
    npm: PathBuf,
    status: RuntimeRecoveryStatus,
}

fn recovery_error(code: &'static str, detail: &str) -> InstallError {
    InstallError::Recovery {
        code,
        detail: detail.into(),
    }
}
fn recovery_digest(bytes: &[u8]) -> String {
    crate::infrastructure::hash::sha256_hex(bytes)
}
fn recovery_optional_digest(bytes: &Option<Vec<u8>>) -> Option<String> {
    bytes.as_deref().map(recovery_digest)
}
fn recovery_record_path(root: &Path) -> PathBuf {
    super::RuntimeStore::new(root).path().to_path_buf()
}
fn recovery_journal_path(root: &Path, id: &str) -> Result<PathBuf, InstallError> {
    let id = uuid::Uuid::parse_str(id)
        .map_err(|_| recovery_error("bad_operation_id", "恢复操作 ID 无效"))?;
    Ok(root
        .join("manager-state/runtime-recovery")
        .join(format!("{id}.json")))
}
fn recovery_validate_source(source: &RuntimeRecoverySource) -> Result<(), InstallError> {
    if !source.archive.is_absolute()
        || source.expected_sha256.len() != 64
        || !source
            .expected_sha256
            .bytes()
            .all(|b| b.is_ascii_hexdigit())
        || source.expected_version.is_empty()
    {
        return Err(recovery_error(
            "untrusted_recovery_source",
            "需要明确版本及固化 SHA-256 的受管安装源",
        ));
    }
    crate::modules::backup::safety::inspect(&source.archive).map_err(InstallError::from)?;
    let inspection = archive::inspect(&source.archive, None)?;
    if inspection.sha256 != source.expected_sha256.to_ascii_lowercase()
        || inspection.version != source.expected_version
    {
        return Err(recovery_error(
            "recovery_source_changed",
            "所选安装源摘要或版本与固化来源不一致",
        ));
    }
    Ok(())
}

/// Bounded snapshot: no old code execution; modes and internal npm links count.
fn recovery_tree_digest(prefix: &Path) -> Result<String, InstallError> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    fn walk(
        root: &Path,
        path: &Path,
        hash: &mut Sha256,
        budget: &mut usize,
        bytes: &mut u64,
    ) -> Result<(), InstallError> {
        if *budget == 0 {
            return Err(recovery_error("recovery_tree_limit", "安装目录条目超限"));
        }
        *budget -= 1;
        let meta = std::fs::symlink_metadata(path)
            .map_err(|e| recovery_error("snapshot_runtime", &e.to_string()))?;
        hash.update(
            path.strip_prefix(root)
                .map_err(|_| recovery_error("snapshot_runtime", "目录越界"))?
                .as_os_str()
                .as_encoded_bytes(),
        );
        hash.update([0]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            hash.update(meta.permissions().mode().to_le_bytes());
        }
        if meta.file_type().is_symlink() {
            let target = std::fs::canonicalize(path)
                .map_err(|e| recovery_error("snapshot_link", &e.to_string()))?;
            let canonical_root = std::fs::canonicalize(root)
                .map_err(|e| recovery_error("snapshot_link", &e.to_string()))?;
            if !target.starts_with(canonical_root) {
                return Err(recovery_error("snapshot_link", "包体链接指向安装目录外"));
            }
            hash.update(b"link");
            hash.update(
                std::fs::read_link(path)
                    .map_err(|e| recovery_error("snapshot_link", &e.to_string()))?
                    .as_os_str()
                    .as_encoded_bytes(),
            );
        } else {
            crate::modules::backup::safety::inspect(path).map_err(InstallError::from)?;
            if meta.is_dir() {
                hash.update(b"dir");
                let mut entries = std::fs::read_dir(path)
                    .map_err(|e| recovery_error("snapshot_directory", &e.to_string()))?
                    .map(|entry| entry.map(|e| e.path()))
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| recovery_error("snapshot_directory", &e.to_string()))?;
                entries.sort();
                for entry in entries {
                    walk(root, &entry, hash, budget, bytes)?;
                }
            } else if meta.is_file() {
                hash.update(b"file");
                hash.update(meta.len().to_le_bytes());
                *bytes = bytes
                    .checked_add(meta.len())
                    .ok_or_else(|| recovery_error("recovery_tree_limit", "安装目录大小超限"))?;
                if *bytes > 8 * 1024 * 1024 * 1024 {
                    return Err(recovery_error("recovery_tree_limit", "安装目录大小超限"));
                }
                let mut file = crate::modules::backup::safety::open_file(path, false)
                    .map_err(InstallError::from)?;
                crate::modules::backup::safety::require_single_link(&file)
                    .map_err(InstallError::from)?;
                let mut buf = [0u8; 65536];
                let mut read = 0u64;
                loop {
                    let n = file
                        .read(&mut buf)
                        .map_err(|e| recovery_error("snapshot_file", &e.to_string()))?;
                    if n == 0 {
                        break;
                    }
                    read += n as u64;
                    if read > meta.len() {
                        return Err(recovery_error("snapshot_file", "读取期间包体变化"));
                    }
                    hash.update(&buf[..n]);
                }
                if read != meta.len() {
                    return Err(recovery_error("snapshot_file", "读取期间包体变化"));
                }
            } else {
                return Err(recovery_error("snapshot_file", "包体包含特殊文件"));
            }
        }
        hash.update([0]);
        Ok(())
    }
    let mut hash = Sha256::new();
    walk(prefix, prefix, &mut hash, &mut 250_000, &mut 0)?;
    Ok(format!("{:x}", hash.finalize()))
}

impl RuntimeRecoveryOperation {
    pub(crate) fn dependency_paths(&self) -> (&Path, &Path) {
        (&self.node, &self.npm)
    }
    pub fn status(&self) -> RuntimeRecoveryStatus {
        self.status.clone()
    }
    /// Prepared cancellation is read-only. Applying/completed work cannot undo.
    pub fn cancel(&mut self) -> Result<RuntimeRecoveryStatus, InstallError> {
        if self.status.phase != RuntimeRecoveryPhase::Prepared {
            return Err(recovery_error(
                "recovery_not_cancellable",
                "恢复已进入执行或终态，不能宣称撤回",
            ));
        }
        self.status.phase = RuntimeRecoveryPhase::Cancelled;
        Ok(self.status())
    }
    pub fn read_status(
        data_root: &Path,
        operation_id: &str,
    ) -> Result<RuntimeRecoveryStatus, InstallError> {
        let path = recovery_journal_path(data_root, operation_id)?;
        crate::modules::backup::safety::check_path(data_root, &path, false)
            .map_err(InstallError::from)?;
        let raw = crate::modules::backup::safety::read_file(&path, 128 * 1024)
            .map_err(InstallError::from)?;
        let status: RuntimeRecoveryStatus = serde_json::from_slice(&raw)
            .map_err(|e| recovery_error("read_recovery_status", &e.to_string()))?;
        if status.preview.operation_id != operation_id || status.preview.desktop_root != data_root {
            return Err(recovery_error("read_recovery_status", "恢复记录身份不匹配"));
        }
        Ok(status)
    }
    fn persist(&self, installer: &RuntimeInstaller<'_>) -> Result<(), InstallError> {
        let path = recovery_journal_path(installer.data_root, &self.preview.operation_id)?;
        crate::modules::backup::safety::check_path(installer.data_root, &path, true)
            .map_err(InstallError::from)?;
        std::fs::create_dir_all(path.parent().expect("journal parent"))
            .map_err(|e| recovery_error("create_recovery_journal", &e.to_string()))?;
        let raw = serde_json::to_vec_pretty(&self.status)
            .map_err(|e| recovery_error("serialize_recovery_status", &e.to_string()))?;
        atomic_write(&path, &raw, 0o600).map_err(InstallError::from)
    }
    fn check_snapshot(&self, installer: &RuntimeInstaller<'_>) -> Result<(), InstallError> {
        let root = installer.installation_root.as_deref().ok_or_else(|| {
            recovery_error(
                "installation_context_missing",
                "恢复需要明确 Desktop 安装上下文",
            )
        })?;
        if root != self.preview.installation_root
            || installer.data_root != self.preview.desktop_root
            || installer.node() != Some(self.node.as_path())
        {
            return Err(recovery_error(
                "recovery_context_changed",
                "安装或数据上下文已改变，请重新预览",
            ));
        }
        paths::validate_install_target(&self.preview.prefix, installer.home.as_deref())?;
        crate::modules::backup::safety::check_path(root, &self.preview.entry, true)
            .map_err(InstallError::from)?;
        let record = recovery_record_path(installer.data_root);
        crate::modules::backup::safety::check_path(installer.data_root, &record, true)
            .map_err(InstallError::from)?;
        if recovery_tree_digest(&self.preview.prefix)? != self.preview.package_tree_sha256
            || read_entry_state(&self.preview.entry)? != self.entry_before
            || read_entry_state(&record)? != self.record_before
        {
            return Err(recovery_error(
                "recovery_snapshot_changed",
                "程序、入口或来源记录已变化，请重新预览",
            ));
        }
        recovery_validate_source(&self.source)
    }
    fn backup_metadata(&self, installer: &RuntimeInstaller<'_>) -> Result<(), InstallError> {
        let dir = &self.preview.metadata_backup;
        crate::modules::backup::safety::check_path(installer.data_root, dir, true)
            .map_err(InstallError::from)?;
        if dir.exists() {
            return Err(recovery_error("backup_exists", "恢复备份已存在，未覆盖"));
        }
        std::fs::create_dir_all(dir)
            .map_err(|e| recovery_error("backup_recovery", &e.to_string()))?;
        for (name, bytes) in [
            ("entry.before", &self.entry_before),
            ("runtime.before.json", &self.record_before),
        ] {
            if let Some(bytes) = bytes {
                let path = dir.join(name);
                atomic_write(&path, bytes, 0o600).map_err(InstallError::from)?;
                if std::fs::read(&path).ok().as_deref() != Some(bytes.as_slice()) {
                    return Err(recovery_error(
                        "backup_readback",
                        "恢复备份读回失败，未替换旧程序",
                    ));
                }
            }
        }
        atomic_write(
            &dir.join("preview.json"),
            &serde_json::to_vec_pretty(&self.preview)
                .map_err(|e| recovery_error("backup_recovery", &e.to_string()))?,
            0o600,
        )
        .map_err(InstallError::from)?;
        self.verify_metadata_backup(installer)
    }

    fn verify_metadata_backup(&self, installer: &RuntimeInstaller<'_>) -> Result<(), InstallError> {
        let dir = &self.preview.metadata_backup;
        for (name, expected) in [
            ("entry.before", self.entry_before.clone()),
            ("runtime.before.json", self.record_before.clone()),
            (
                "preview.json",
                Some(
                    serde_json::to_vec_pretty(&self.preview)
                        .map_err(|e| recovery_error("backup_recovery", &e.to_string()))?,
                ),
            ),
        ] {
            let path = dir.join(name);
            crate::modules::backup::safety::check_path(installer.data_root, &path, true)
                .map_err(InstallError::from)?;
            if read_entry_state(&path)? != expected {
                return Err(recovery_error(
                    "backup_readback",
                    "恢复备份不完整或被修改，未替换旧程序",
                ));
            }
        }
        Ok(())
    }
}

impl RuntimeInstaller<'_> {
    /// Read-only; admits damaged packages only with positive managed provenance.
    pub fn prepare_recovery(
        &self,
        source: RuntimeRecoverySource,
        npm: PathBuf,
        service: &dyn RecoveryServiceBoundary,
    ) -> Result<RuntimeRecoveryOperation, InstallError> {
        let root = self.installation_root.as_deref().ok_or_else(|| {
            recovery_error(
                "installation_context_missing",
                "恢复需要明确 Desktop 安装上下文",
            )
        })?;
        if root.starts_with(self.data_root) || self.data_root.starts_with(root) {
            return Err(recovery_error(
                "runtime_data_overlap",
                "安装根与管理器工作根必须分离",
            ));
        }
        let node = self
            .node()
            .ok_or_else(|| recovery_error("node_missing", "恢复需要固定 Node 绝对路径"))?
            .to_path_buf();
        paths::validate_executable(&node)?;
        if npm.file_name().is_some_and(|name| name == "npm-cli.js") {
            crate::modules::backup::safety::read_file(&npm, 1024 * 1024)
                .map_err(InstallError::from)?;
        } else {
            paths::validate_executable(&npm)?;
        }
        recovery_validate_source(&source)?;
        let prefix = root.join(super::MANAGED_PREFIX_RELATIVE);
        let entry = root.join(MANAGED_ENTRY_RELATIVE);
        paths::validate_install_target(&prefix, self.home.as_deref())?;
        crate::modules::backup::safety::check_path(root, &entry, true)
            .map_err(InstallError::from)?;
        let record_path = recovery_record_path(self.data_root);
        crate::modules::backup::safety::check_path(self.data_root, &record_path, true)
            .map_err(InstallError::from)?;
        let record_before = read_entry_state(&record_path)?;
        let entry_before = read_entry_state(&entry)?;
        let record = record_before
            .as_deref()
            .and_then(|b| serde_json::from_slice::<super::RuntimeSourceRecord>(b).ok());
        let manifest_path = prefix.join(MANIFEST_FILENAME);
        crate::modules::backup::safety::check_path(&prefix, &manifest_path, true)
            .map_err(InstallError::from)?;
        let manifest = read_entry_state(&manifest_path)?
            .as_deref()
            .and_then(|b| serde_json::from_slice::<RuntimeManifest>(b).ok());
        let package_path = prefix.join(PACKAGE_SUBPATH).join("package.json");
        crate::modules::backup::safety::check_path(&prefix, &package_path, true)
            .map_err(InstallError::from)?;
        let package = read_entry_state(&package_path)?
            .as_deref()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(b).ok());
        let manifest_owned = manifest.as_ref().is_some_and(|m| {
            m.package == OFFICIAL_PACKAGE
                && !m.version.is_empty()
                && m.tarball_sha256.len() == 64
                && m.tarball_sha256.bytes().all(|b| b.is_ascii_hexdigit())
        });
        let record_owned = record.as_ref().is_some_and(|r| {
            r.schema_version == super::RUNTIME_SCHEMA_VERSION
                && r.source == super::RuntimeSourceKind::Managed
                && r.path.as_deref().map(Path::new) == Some(entry.as_path())
                && r.history.iter().any(|h| {
                    h.result == "succeeded"
                        && h.package == OFFICIAL_PACKAGE
                        && Path::new(&h.target) == prefix
                })
        });
        let package_owned = package
            .as_ref()
            .is_some_and(|p| p["name"].as_str() == Some(OFFICIAL_PACKAGE));
        if !(manifest_owned || record_owned && package_owned) {
            return Err(recovery_error(
                "recovery_unknown_program",
                "现目录缺少可验证受管归属，保留原件并拒绝恢复",
            ));
        }
        let service = service.snapshot()?;
        if matches!(service, RecoveryServiceState::Unknown)
            || matches!(&service, RecoveryServiceState::Owned { identity } if identity.is_empty())
        {
            return Err(recovery_error(
                "recovery_service_unknown",
                "无法证明当前本用户服务归属，未准备恢复",
            ));
        }
        let operation_id = uuid::Uuid::new_v4().to_string();
        let package_version = package
            .as_ref()
            .and_then(|p| p["version"].as_str())
            .map(str::to_string);
        let manifest_version = manifest.as_ref().map(|m| m.version.clone());
        let source_version = record.as_ref().and_then(|r| r.resolved_version.clone());
        let consistency = if validate_managed_installation(root, self.node()).is_ok()
            && package_version.is_some()
            && package_version == manifest_version
            && package_version == source_version
        {
            "consistent"
        } else {
            "mismatchOrCorrupted"
        }
        .to_string();
        let preview = RuntimeRecoveryPreview {
            retained_prefix: prefix.with_file_name(format!("opencodex.recovery-{operation_id}")),
            metadata_backup: self
                .data_root
                .join("backups/runtime-recovery")
                .join(&operation_id),
            package_tree_sha256: recovery_tree_digest(&prefix)?,
            entry_sha256: recovery_optional_digest(&entry_before),
            source_record_sha256: recovery_optional_digest(&record_before),
            selected_archive: source.archive.clone(),
            selected_sha256: source.expected_sha256.to_ascii_lowercase(),
            selected_version: source.expected_version.clone(),
            operation_id,
            installation_root: root.to_path_buf(),
            desktop_root: self.data_root.to_path_buf(),
            prefix,
            entry,
            package_version,
            manifest_version,
            source_version,
            consistency,
            service,
        };
        let status = RuntimeRecoveryStatus {
            preview: preview.clone(),
            phase: RuntimeRecoveryPhase::Prepared,
            restart_required: false,
            detail: None,
        };
        Ok(RuntimeRecoveryOperation {
            preview,
            source,
            entry_before,
            record_before,
            node,
            npm,
            status,
        })
    }

    /// Caller holds shared installation/storage/preferences leases until worker
    /// completion. Confirmation must equal the exact frozen operation ID.
    pub fn apply_recovery(
        &self,
        operation: &mut RuntimeRecoveryOperation,
        confirmation: &str,
        service: &dyn RecoveryServiceBoundary,
    ) -> Result<InstallOutcome, InstallError> {
        if operation.status.phase != RuntimeRecoveryPhase::Prepared
            || confirmation != operation.preview.operation_id
        {
            return Err(recovery_error(
                "recovery_confirmation_required",
                "需要确认本次恢复预览的 operationId",
            ));
        }
        self.check_cancel()?;
        operation.check_snapshot(self)?;
        if service.snapshot()? != operation.preview.service {
            return Err(recovery_error(
                "recovery_service_changed",
                "服务状态或归属已改变，请重新预览",
            ));
        }
        operation.status.phase = RuntimeRecoveryPhase::Applying;
        operation.persist(self)?;
        let result = (|| {
            operation.backup_metadata(self)?;
            if let RecoveryServiceState::Owned { identity } = &operation.preview.service {
                service.stop_owned(identity)?;
                operation.status.restart_required = true;
            }
            if service.snapshot()? != RecoveryServiceState::Stopped {
                return Err(recovery_error(
                    "recovery_stop_unconfirmed",
                    "未确认本用户服务停止，未替换程序",
                ));
            }
            self.install_inner(
                &InstallRequest {
                    prefix: operation.preview.prefix.clone(),
                    source: InstallSource::Offline {
                        archive: operation.source.archive.clone(),
                    },
                    allow_scripts: false,
                    npm_path: Some(operation.npm.clone()),
                    node_path: Some(operation.node.clone()),
                },
                Some(operation),
                Some(service),
            )
        })();
        operation.status.phase = if result.is_ok() {
            RuntimeRecoveryPhase::Succeeded
        } else {
            RuntimeRecoveryPhase::Failed
        };
        operation.status.restart_required |= result.is_ok();
        operation.status.detail = result.as_ref().err().map(InstallError::message);
        // A persistence error cannot claim that a completed activation rolled back.
        if let Err(error) = operation.persist(self) {
            operation.status.detail = Some(format!(
                "{}; actual phase: {:?}",
                error.message(),
                operation.status.phase
            ));
            return Err(error);
        }
        result
    }
}

#[cfg(test)]
#[path = "install_v2_tests.rs"]
mod install_v2_tests;

/// Verified fixed paths for managed-only resolution. No discovery, PATH lookup,
/// command execution or implicit executable-only fallback occurs here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagedRuntimeIdentity {
    pub installation_root: PathBuf,
    pub prefix: PathBuf,
    pub entry: PathBuf,
    pub node: PathBuf,
    pub package_version: String,
}

/// Paths derive solely from the trusted Desktop installation context.
pub fn managed_dependency_paths(root: &Path) -> (PathBuf, PathBuf) {
    #[cfg(windows)]
    {
        (
            root.join("runtime/node/node.exe"),
            root.join("runtime/node/node_modules/npm/bin/npm-cli.js"),
        )
    }
    #[cfg(not(windows))]
    {
        (
            root.join("runtime/node/bin/node"),
            root.join("runtime/node/lib/node_modules/npm/bin/npm-cli.js"),
        )
    }
}

/// Resolve Node only from the installed activation record. Its launcher/package/
/// bin digests and exact generated launcher must agree before it becomes usable.
pub fn resolve_managed_installation(root: &Path) -> Result<ManagedRuntimeIdentity, InstallError> {
    let prefix = root.join(super::MANAGED_PREFIX_RELATIVE);
    if super::protection::installation_root_for_prefix(&prefix).map_err(InstallError::from)? != root
    {
        return Err(recovery_error("invalid_install_root", "安装上下文无效"));
    }
    let entry = root.join(MANAGED_ENTRY_RELATIVE);
    crate::modules::backup::safety::check_path(root, &prefix, false).map_err(InstallError::from)?;
    crate::modules::backup::safety::check_path(root, &entry, false).map_err(InstallError::from)?;
    paths::validate_executable(&entry)?;
    validate_existing_prefix(&prefix)?;
    let manifest_path = prefix.join(MANIFEST_FILENAME);
    let raw = crate::modules::backup::safety::read_file(&manifest_path, 64 * 1024)
        .map_err(InstallError::from)?;
    let manifest: RuntimeManifest = serde_json::from_slice(&raw)
        .map_err(|e| recovery_error("read_manifest", &e.to_string()))?;
    let proof = manifest.activation.as_ref().ok_or_else(|| {
        recovery_error(
            "activation_proof_missing",
            "缺少包含固定 Node 的激活证明，请先恢复安装",
        )
    })?;
    let package_path = prefix.join(PACKAGE_SUBPATH).join("package.json");
    crate::modules::backup::safety::check_path(&prefix, &package_path, false)
        .map_err(InstallError::from)?;
    let package: serde_json::Value = serde_json::from_slice(
        &crate::modules::backup::safety::read_file(&package_path, 64 * 1024)
            .map_err(InstallError::from)?,
    )
    .map_err(|e| recovery_error("parse_package", &e.to_string()))?;
    let bin = normalize_bin(&archive::resolve_bin(&package).ok_or(InstallError::ScriptsRequired)?);
    if bin.is_empty() {
        return Err(InstallError::ScriptsRequired);
    }
    proof.verify(&prefix, &bin).map_err(InstallError::from)?;
    let script = prefix.join(PACKAGE_SUBPATH).join(bin);
    crate::modules::backup::safety::check_path(&prefix, &script, false)
        .map_err(InstallError::from)?;
    if !is_executable_file(&script) {
        return Err(InstallError::ScriptsRequired);
    }
    let node = proof.node();
    paths::validate_executable(node)?;
    if read_entry_state(&entry)?.as_deref() != Some(entry_script(Some(node), &script).as_bytes()) {
        return Err(recovery_error(
            "managed_entry_mismatch",
            "受管入口与激活记录的包体/Node 不一致，请先预览恢复",
        ));
    }
    Ok(ManagedRuntimeIdentity {
        installation_root: root.into(),
        prefix,
        entry,
        node: node.into(),
        package_version: manifest.version,
    })
}

/// Sole managed-only admission: callers inject managed_dependency_paths(I).0.
/// The recorded Node is only a consistency witness and must equal that fixed path.
/// Missing Node/proof never falls back to executable-only admission.
pub fn validate_managed_installation(root: &Path, node: Option<&Path>) -> Result<(), InstallError> {
    let node =
        node.ok_or_else(|| recovery_error("node_missing", "受管入口需要固定的 Node 绝对路径"))?;
    let identity = resolve_managed_installation(root)?;
    if identity.node != node {
        return Err(recovery_error(
            "managed_node_mismatch",
            "指定 Node 与受管激活记录不一致",
        ));
    }
    Ok(())
}

#[cfg(all(test, windows))]
#[path = "install_windows_path_tests.rs"]
mod windows_path_tests;

#[cfg(all(test, unix))]
#[path = "npm_proxy_tests.rs"]
mod npm_proxy_tests;
#[cfg(all(test, unix))]
#[path = "npm_proxy_transport_tests.rs"]
mod npm_proxy_transport_tests;
