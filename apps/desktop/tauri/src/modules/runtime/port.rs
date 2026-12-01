//! Per-user Desktop settings for the runtime launch port.
use crate::{
    errors::{AppError, AppResult},
    infrastructure::{atomic_write::atomic_write_before_replace, locking::TargetFileLock},
    modules::backup::safety,
};
use serde::{Deserialize, Serialize};
use std::{
    net::{Ipv4Addr, TcpListener},
    path::{Path, PathBuf},
    time::Instant,
};

const SETTINGS: &str = "manager-state/runtime-port-settings.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Auto,
    Fixed,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Saved {
    schema_version: u32,
    home: PathBuf,
    mode: Mode,
    port: u16,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub mode: Mode,
    pub port: Option<u16>,
    pub revision: String,
    #[serde(skip)]
    pub reconciliation_required: bool,
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SaveRequest {
    pub mode: Mode,
    pub port: Option<u16>,
    pub expected_revision: String,
}
fn error(code: &str, message: &str) -> AppError {
    AppError::RuntimeManaged {
        code: code.into(),
        detail: message.into(),
    }
}
fn hash(bytes: &[u8]) -> String {
    crate::infrastructure::hash::sha256_hex(bytes)
}
fn read_settings(root: &Path) -> AppResult<Option<Vec<u8>>> {
    let path = root.join(SETTINGS);
    safety::check_path(root, &path, true)?;
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(error("port_read", "端口设置无法读取")),
        Ok(_) => Ok(Some(safety::read_file(&path, 4096)?)),
    }
}

pub fn load(root: &Path, home: &Path) -> AppResult<Snapshot> {
    check_context(root, home)?;
    let Some(bytes) = read_settings(root)? else {
        return Ok(Snapshot {
            mode: Mode::Auto,
            port: None,
            revision: hash(b""),
            reconciliation_required: false,
        });
    };
    let saved: Saved = serde_json::from_slice(&bytes)
        .map_err(|_| error("port_settings_invalid", "端口设置记录损坏，原记录已保留"))?;
    if saved.schema_version != 1 || saved.home != home || saved.port == 0 {
        return Err(error(
            "port_settings_invalid",
            "端口设置结构、HOME 或数值不一致",
        ));
    }
    Ok(Snapshot {
        mode: saved.mode,
        port: Some(saved.port),
        revision: hash(&bytes),
        reconciliation_required: false,
    })
}

fn check_context(root: &Path, home: &Path) -> AppResult<()> {
    if !root.is_absolute() || !home.is_absolute() {
        return Err(error("port_context", "端口配置需要当前用户的明确目录"));
    }
    Ok(())
}

fn checked_listener(mode: Mode, port: Option<u16>) -> AppResult<TcpListener> {
    let port = match mode {
        Mode::Auto => 0,
        Mode::Fixed => port
            .filter(|p| *p != 0)
            .ok_or_else(|| error("port_invalid", "请输入1～65535之间的整数端口"))?,
    };
    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(|e| match e.kind() {
        std::io::ErrorKind::AddrInUse => error(
            "port_conflict",
            &format!("端口 {port} 已被占用，请调整端口或重新分配"),
        ),
        std::io::ErrorKind::PermissionDenied => error("port_permission", "没有权限监听所选端口"),
        _ => error("port_check_failed", "无法检查空闲端口，原设置已保留"),
    })
}
pub fn save(root: &Path, home: &Path, request: &SaveRequest) -> AppResult<Snapshot> {
    let settings = PortSettingsGuard::lock(root, home, None)?;
    let before = settings.read()?;
    if before.revision != request.expected_revision {
        return Err(error("port_stale", "端口设置已变化，请刷新后重试"));
    }
    let reservation = checked_listener(request.mode, request.port)?;
    settings.write(request.mode, reserved_port(&reservation)?)
}

fn check_deadline(deadline: Option<Instant>) -> AppResult<()> {
    if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
        return Err(AppError::Timeout);
    }
    Ok(())
}

fn reserved_port(listener: &TcpListener) -> AppResult<u16> {
    Ok(listener
        .local_addr()
        .map_err(|_| error("port_check_failed", "无法读取已检查端口"))?
        .port())
}

/// Coordinates Save and Start on the same settings target. A native Start
/// keeps this guard beyond port planning, through its process creation proof.
pub(crate) struct PortSettingsGuard<'a> {
    root: &'a Path,
    home: &'a Path,
    path: PathBuf,
    deadline: Option<Instant>,
    _lock: TargetFileLock,
}

impl<'a> PortSettingsGuard<'a> {
    pub(crate) fn lock_for_start(
        root: &'a Path,
        home: &'a Path,
        deadline: Instant,
    ) -> AppResult<Self> {
        Self::lock(root, home, Some(deadline))
    }

    fn lock(root: &'a Path, home: &'a Path, deadline: Option<Instant>) -> AppResult<Self> {
        check_context(root, home)?;
        check_deadline(deadline)?;
        let path = root.join(SETTINGS);
        safety::check_path(root, &path, true)?;
        safety::check_path(
            root,
            &crate::infrastructure::locking::lock_path_for(&path),
            true,
        )?;
        let lock = match deadline {
            Some(deadline) => TargetFileLock::lock_until(&path, deadline)?,
            None => TargetFileLock::lock(&path)?,
        };
        Ok(Self {
            root,
            home,
            path,
            deadline,
            _lock: lock,
        })
    }

    pub(crate) fn read(&self) -> AppResult<Snapshot> {
        check_deadline(self.deadline)?;
        load(self.root, self.home)
    }

    pub(crate) fn plan_start(&self) -> AppResult<StartPortPlan<'_, 'a>> {
        let before = self.read()?;
        let reservation = if let Some(port) = before.port {
            match checked_listener(Mode::Fixed, Some(port)) {
                Ok(reservation) => reservation,
                Err(AppError::RuntimeManaged { code, .. })
                    if code == "port_conflict" && before.mode == Mode::Auto =>
                {
                    checked_listener(Mode::Auto, None)?
                }
                Err(error) => return Err(error),
            }
        } else {
            checked_listener(Mode::Auto, None)?
        };
        check_deadline(self.deadline)?;
        Ok(StartPortPlan {
            guard: self,
            before,
            port: reserved_port(&reservation)?,
            _reservation: reservation,
        })
    }

    fn write(&self, mode: Mode, port: u16) -> AppResult<Snapshot> {
        self.write_bytes(&self.encode(mode, port)?)
    }

    fn encode(&self, mode: Mode, port: u16) -> AppResult<Vec<u8>> {
        let desired = Saved {
            schema_version: 1,
            home: self.home.to_path_buf(),
            mode,
            port,
        };
        serde_json::to_vec(&desired).map_err(|_| AppError::NotConfigured)
    }

    fn write_bytes(&self, bytes: &[u8]) -> AppResult<Snapshot> {
        check_deadline(self.deadline)?;
        atomic_write_before_replace(&self.path, bytes, 0o600, || check_deadline(self.deadline))?;
        let verified = load(self.root, self.home)?;
        if verified.revision != hash(bytes) {
            return Err(error(
                "port_save_unconfirmed",
                "端口设置写入后未能核验，请刷新设置",
            ));
        }
        Ok(verified)
    }
}

/// Planning reserves a loopback port without writing settings. Commit after
/// native rechecks. Consuming the plan releases the socket, leaving the caller's
/// settings guard held while the child binds.
pub(crate) struct StartPortPlan<'guard, 'context> {
    guard: &'guard PortSettingsGuard<'context>,
    before: Snapshot,
    port: u16,
    _reservation: TcpListener,
}

impl<'guard, 'context> StartPortPlan<'guard, 'context> {
    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    #[cfg(any(windows, test))]
    pub(crate) fn capture_preimage(&self) -> AppResult<StartPortPreimage<'guard, 'context>> {
        let original = read_settings(self.guard.root)?;
        if hash(original.as_deref().unwrap_or_default()) != self.before.revision {
            return Err(error("port_stale", "端口设置已变化，请刷新后重试"));
        }
        check_deadline(self.guard.deadline)?;
        let replacement = if self.before.port == Some(self.port) {
            None
        } else {
            Some(self.guard.encode(self.before.mode, self.port)?)
        };
        Ok(StartPortPreimage {
            guard: self.guard,
            original,
            replacement,
        })
    }

    pub(crate) fn commit(self) -> AppResult<Snapshot> {
        let current = self.guard.read()?;
        if current.revision != self.before.revision {
            return Err(error("port_stale", "端口设置已变化，请刷新后重试"));
        }
        check_deadline(self.guard.deadline)?;
        if current.port == Some(self.port()) {
            return Ok(current);
        }
        self.guard.write(current.mode, self.port())
    }
}

/// Retained under the original settings lock, including if commit fails after
/// replacement. Only a caller that proved no process was created may restore it.
#[cfg(any(windows, test))]
pub(crate) struct StartPortPreimage<'guard, 'context> {
    guard: &'guard PortSettingsGuard<'context>,
    original: Option<Vec<u8>>,
    replacement: Option<Vec<u8>>,
}

#[cfg(any(windows, test))]
impl StartPortPreimage<'_, '_> {
    pub(crate) fn restore(self) -> AppResult<()> {
        let guard = self.guard;
        check_deadline(guard.deadline)?;
        let current = read_settings(guard.root)?;
        if current != self.original {
            if current.is_none() || current != self.replacement {
                return Err(error("port_stale", "端口设置已变化，无法确认回退"));
            }
            check_deadline(guard.deadline)?;
            match &self.original {
                Some(bytes) => {
                    guard.write_bytes(bytes)?;
                }
                None => std::fs::remove_file(&guard.path)
                    .map_err(|_| error("port_rollback", "无法恢复端口设置缺席状态"))?,
            }
        }
        if read_settings(guard.root)? != self.original {
            return Err(error("port_rollback", "端口设置回退后未能核验"));
        }
        check_deadline(guard.deadline)
    }
}

pub fn prepare_start(root: &Path, home: &Path, deadline: Instant) -> AppResult<Snapshot> {
    let settings = PortSettingsGuard::lock_for_start(root, home, deadline)?;
    settings.plan_start()?.commit()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::atomic_write::atomic_write;
    use std::time::Duration;

    fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let root = base.join("desktop");
        let home = base.join("opencodex/home");
        crate::infrastructure::platform::create_private_dir_all(&root, 0o700).unwrap();
        crate::infrastructure::platform::create_private_dir_all(&home, 0o700).unwrap();
        (temp, root, home)
    }

    #[test]
    fn automatic_port_wait_honors_start_deadline_and_keeps_original_settings() {
        let (_temp, root, home) = fixture();
        let occupied = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = occupied.local_addr().unwrap().port();
        let path = root.join(SETTINGS);
        let original = serde_json::to_vec(&Saved {
            schema_version: 1,
            home: home.clone(),
            mode: Mode::Auto,
            port,
        })
        .unwrap();
        atomic_write(&path, &original, 0o600).unwrap();
        let guard = TargetFileLock::lock(&path).unwrap();

        let started = Instant::now();
        let result = prepare_start(&root, &home, started + Duration::from_millis(250));

        assert!(matches!(result, Err(AppError::Timeout)), "{result:?}");
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(std::fs::read(&path).unwrap(), original);

        drop(guard);
        let saved = prepare_start(&root, &home, Instant::now() + Duration::from_secs(3)).unwrap();
        assert_ne!(saved.port, Some(port));
        assert_eq!(load(&root, &home).unwrap().revision, saved.revision);
    }

    #[test]
    fn reusable_saved_port_waits_for_the_settings_lock() {
        let (_temp, root, home) = fixture();
        let saved = prepare_start(&root, &home, Instant::now() + Duration::from_secs(3)).unwrap();
        let guard = TargetFileLock::lock(&root.join(SETTINGS)).unwrap();
        let deadline = Instant::now() + Duration::from_millis(250);
        assert!(matches!(
            prepare_start(&root, &home, deadline),
            Err(AppError::Timeout)
        ));
        drop(guard);
        let reused = prepare_start(&root, &home, Instant::now() + Duration::from_secs(3)).unwrap();
        assert_eq!(reused.revision, saved.revision);
    }

    #[test]
    fn port_plan_reserves_without_writing_and_commit_keeps_the_settings_guard() {
        let (_temp, root, home) = fixture();
        let deadline = Instant::now() + Duration::from_secs(5);
        let guard = PortSettingsGuard::lock_for_start(&root, &home, deadline).unwrap();
        let plan = guard.plan_start().unwrap();
        assert!(TcpListener::bind((Ipv4Addr::LOCALHOST, plan.port())).is_err());
        drop(plan);
        assert!(!root.join(SETTINGS).exists());

        let plan = guard.plan_start().unwrap();
        let port = plan.port();
        assert_eq!(plan.commit().unwrap().port, Some(port));
        assert!(TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok());
        assert!(matches!(
            prepare_start(&root, &home, Instant::now() + Duration::from_millis(250)),
            Err(AppError::Timeout)
        ));
        drop(guard);
        assert_eq!(load(&root, &home).unwrap().port, Some(port));
    }

    #[test]
    fn failed_creation_restores_original_port_file_or_absence() {
        let (_temp, root, home) = fixture();
        let path = root.join(SETTINGS);
        let guard = PortSettingsGuard::lock_for_start(
            &root,
            &home,
            Instant::now() + Duration::from_secs(5),
        )
        .unwrap();
        let occupied = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let original = serde_json::to_vec_pretty(&Saved {
            schema_version: 1,
            home: home.clone(),
            mode: Mode::Auto,
            port: occupied.local_addr().unwrap().port(),
        })
        .unwrap();
        for previous in [None, Some(original)] {
            if let Some(bytes) = &previous {
                atomic_write(&path, bytes, 0o600).unwrap();
            }
            let before = guard.read().unwrap();
            let plan = guard.plan_start().unwrap();
            let preimage = plan.capture_preimage().unwrap();
            assert_ne!(plan.commit().unwrap().revision, before.revision);
            preimage.restore().unwrap();
            assert_eq!(read_settings(&root).unwrap(), previous);
            assert_eq!(guard.read().unwrap().revision, before.revision);
        }
    }

    #[test]
    fn failed_creation_preserves_unexpected_port_file() {
        let (_temp, root, home) = fixture();
        let guard = PortSettingsGuard::lock_for_start(
            &root,
            &home,
            Instant::now() + Duration::from_secs(5),
        )
        .unwrap();
        let plan = guard.plan_start().unwrap();
        let preimage = plan.capture_preimage().unwrap();
        plan.commit().unwrap();
        let path = root.join(SETTINGS);
        atomic_write(&path, b"concurrent change", 0o600).unwrap();
        assert!(
            matches!(preimage.restore(), Err(AppError::RuntimeManaged { code, .. }) if code == "port_stale")
        );
        assert_eq!(std::fs::read(path).unwrap(), b"concurrent change");
    }

    #[test]
    fn auto_is_independent_of_native_config_and_reallocates_on_collision() {
        let (_temp, root, home) = fixture();
        let native = home.join("config.json");
        let first = prepare_start(&root, &home, Instant::now() + Duration::from_secs(5)).unwrap();
        assert!(!native.exists());
        atomic_write(&native, b"malformed native config", 0o600).unwrap();
        assert_eq!(load(&root, &home).unwrap().revision, first.revision);
        let _held = TcpListener::bind((Ipv4Addr::LOCALHOST, first.port.unwrap())).unwrap();
        let second = prepare_start(&root, &home, Instant::now() + Duration::from_secs(5)).unwrap();
        assert_eq!(second.mode, Mode::Auto);
        assert_ne!(second.port, first.port);
        assert_eq!(load(&root, &home).unwrap().port, second.port);
        assert_eq!(std::fs::read(native).unwrap(), b"malformed native config");
        assert!(!home.join("config-mutation.sqlite").exists());
        assert!(!home.join("config.json.lock").exists());
    }

    #[test]
    fn fixed_rejects_invalid_occupied_and_stale_requests() {
        let (_temp, root, home) = fixture();
        let before = load(&root, &home).unwrap();
        let held = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let mut request = SaveRequest {
            mode: Mode::Fixed,
            port: Some(0),
            expected_revision: before.revision,
        };
        assert!(
            matches!(save(&root, &home, &request), Err(AppError::RuntimeManaged { code, .. }) if code == "port_invalid")
        );
        request.port = Some(held.local_addr().unwrap().port());
        assert!(
            matches!(save(&root, &home, &request), Err(AppError::RuntimeManaged { code, .. }) if code == "port_conflict")
        );
        drop(held);
        let saved = save(&root, &home, &request).unwrap();
        assert_eq!(saved.mode, Mode::Fixed);
        assert!(
            matches!(save(&root, &home, &request), Err(AppError::RuntimeManaged { code, .. }) if code == "port_stale")
        );
        let _held = TcpListener::bind((Ipv4Addr::LOCALHOST, saved.port.unwrap())).unwrap();
        assert!(
            matches!(prepare_start(&root, &home, Instant::now() + Duration::from_secs(5)), Err(AppError::RuntimeManaged { code, .. }) if code == "port_conflict")
        );
        assert_eq!(load(&root, &home).unwrap().revision, saved.revision);
    }

    #[test]
    fn damaged_settings_are_preserved() {
        let (_temp, root, home) = fixture();
        let before = load(&root, &home).unwrap();
        let path = root.join(SETTINGS);
        atomic_write(&path, b"", 0o600).unwrap();
        assert!(save(
            &root,
            &home,
            &SaveRequest {
                mode: Mode::Auto,
                port: None,
                expected_revision: before.revision
            }
        )
        .is_err());
        assert_eq!(std::fs::read(path).unwrap(), b"");
    }
}
