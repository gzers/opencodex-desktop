#![cfg(windows)]
#[path = "../../apps/desktop/tauri/src/infrastructure/windows_official_runtime024/mod.rs"]
pub mod backend;
#[path = "../../apps/desktop/tauri/src/infrastructure/client_home.rs"]
pub mod client_home;
#[path = "."]
pub mod infrastructure {
    pub use crate::backend as windows_official_runtime024;
    // PATH tests relaunch this harness using the product module's exact name.
    #[path = "../../apps/desktop/tauri/src/infrastructure/windows_cli024.rs"]
    pub mod windows_cli024;
}

#[cfg(test)]
mod tests {
    use super::backend::*;
    use std::{
        fs, io,
        path::PathBuf,
        process::{self, Command},
        sync::atomic::{AtomicU64, Ordering},
        time::{Duration, Instant, SystemTime, UNIX_EPOCH},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!(
                "ocxd024-native-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).expect("remove exact new test directory");
        }
    }
    #[test]
    fn real_token_user_is_observed() {
        let a = current_identity().unwrap();
        assert!(a.sid.starts_with("S-1-5-21-"));
        assert!((1..=3).contains(&a.elevation_type));
        assert_eq!(a, current_identity().unwrap());
    }
    #[test]
    fn private_record_pins_bytes_and_generation() {
        let f = Fixture::new();
        let root = f.0.join("private");
        let dir = create_private_directory(&root).unwrap();
        let path = root.join("record");
        let mut record = PrivateRecord::create(&path, b"synthetic", 64).unwrap();
        assert_eq!(record.read().unwrap(), b"synthetic");
        assert!(fs::write(&path, b"forbidden").is_err());
        assert!(fs::rename(&path, root.join("replaced")).is_err());
        assert!(fs::rename(&root, f.0.join("moved")).is_err());
        assert!(PrivateRecord::create(&path, b"overwrite", 64).is_err());
        let id = record.identity();
        drop(record);
        let mut read = PrivateRecord::open(&path, 64).unwrap();
        assert_eq!(id, read.identity());
        assert_eq!(read.read().unwrap(), b"synthetic");
        drop(read);
        drop(dir);
    }
    #[test]
    fn linked_or_broad_objects_are_refused_without_repair() {
        let f = Fixture::new();
        let broad = f.0.join("broad");
        fs::create_dir(&broad).unwrap();
        fs::write(broad.join("old"), b"keep").unwrap();
        assert!(PinnedDirectory::open_private(&broad).is_err());
        assert!(PrivateRecord::open(&broad.join("old"), 64).is_err());
        assert_eq!(fs::read(broad.join("old")).unwrap(), b"keep");
        let root = f.0.join("private");
        let dir = create_private_directory(&root).unwrap();
        let path = root.join("record");
        drop(PrivateRecord::create(&path, b"keep", 64).unwrap());
        fs::hard_link(&path, root.join("hard")).unwrap();
        assert!(PrivateRecord::open(&path, 64).is_err());
        drop(dir);
    }
    #[test]
    fn unsafe_names_and_bounds_fail_before_creation() {
        let f = Fixture::new();
        let dir = create_private_directory(&f.0.join("private")).unwrap();
        for name in ["CON", "stream:secret", "trailing.", "bad ", "sub/../out"] {
            assert!(PrivateRecord::create(&dir.path().join(name), b"x", 64).is_err());
        }
        assert!(PrivateRecord::create(&dir.path().join("large"), b"123", 2).is_err());
        assert!(!dir.path().join("large").exists());
        assert_eq!(
            PrivateRecord::open(&dir.path().join("missing"), 64)
                .err()
                .unwrap()
                .kind(),
            io::ErrorKind::NotFound
        );
    }

    struct RegistrationFixture {
        data: PinnedDirectory,
        program: PinnedDirectory,
        home: PathBuf,
        deadline: Instant,
        _root: Fixture,
    }

    impl RegistrationFixture {
        fn new() -> Self {
            let profile = std::env::var_os("USERPROFILE").expect("current Windows Profile");
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root = PathBuf::from(profile).join(format!(
                "ocxd024-registration-test-{}-{nonce}",
                std::process::id()
            ));
            fs::create_dir(&root).expect("fresh Profile fixture root");
            let root = Fixture(root);
            Self {
                data: create_private_directory(&root.0.join("desktop")).unwrap(),
                program: create_private_directory(&root.0.join("program")).unwrap(),
                home: root.0.join("home"),
                deadline: Instant::now() + Duration::from_secs(5),
                _root: root,
            }
        }

        fn provision(&self) -> io::Result<PinnedDirectory> {
            Registration::provision_home(&self.data, &self.home, &self.program, self.deadline)
        }

        fn open<'a>(&'a self, home: &'a PinnedDirectory) -> io::Result<Registration<'a>> {
            Registration::open(&self.data, home, &self.program, self.deadline)
        }

        fn observe(&self, home: &PinnedDirectory) -> io::Result<RegistrationState> {
            Registration::observe(&self.data, home, &self.program, self.deadline)
        }
    }

    #[test]
    fn registration_rollback_requires_original_bound_launch() {
        let f = RegistrationFixture::new();
        let home = f.provision().unwrap();
        assert_eq!(f.observe(&home).unwrap(), RegistrationState::Fresh);
        let mut writer = f.open(&home).unwrap();
        assert!(f.open(&home).is_err(), "second writer must be refused");
        assert!(
            f.observe(&home).is_err(),
            "concurrent read must fail closed"
        );
        let launch = writer.begin(RegistrationState::Fresh, f.deadline).unwrap();
        let first = launch.generation();
        drop(writer);
        assert_eq!(f.observe(&home).unwrap(), RegistrationState::Pending(first));

        let mut successor = f.open(&home).unwrap();
        assert!(successor
            .begin(RegistrationState::Fresh, f.deadline)
            .is_err());
        drop(successor);
        assert_eq!(f.observe(&home).unwrap(), RegistrationState::Pending(first));

        let other = RegistrationFixture::new();
        let other_home = other.provision().unwrap();
        let mut other_writer = other.open(&other_home).unwrap();
        let other_launch = other_writer
            .begin(RegistrationState::Fresh, other.deadline)
            .unwrap();
        assert_eq!(other_launch.generation(), first);
        drop(other_writer);

        let mut writer = f.open(&home).unwrap();
        let refusal = writer
            .record_no_creation_rollback(other_launch.cancel_before_creation(), f.deadline, || {
                panic!("foreign registration attempted to restore this port")
            })
            .unwrap_err();
        assert_eq!(
            refusal.to_string(),
            "rollback belongs to a different registration"
        );
        drop(writer);
        assert_eq!(f.observe(&home).unwrap(), RegistrationState::Pending(first));
        assert_eq!(
            other.observe(&other_home).unwrap(),
            RegistrationState::Pending(first)
        );

        let mut writer = f.open(&home).unwrap();
        writer
            .record_no_creation_rollback(launch.cancel_before_creation(), f.deadline, || Ok(()))
            .unwrap();
        drop(writer);
        assert_eq!(
            f.observe(&home).unwrap(),
            RegistrationState::RolledBack(first)
        );
        let mut writer = f.open(&home).unwrap();
        let next = writer
            .begin(RegistrationState::RolledBack(first), f.deadline)
            .unwrap();
        let second = next.generation();
        assert_eq!(second, first + 1);
        writer
            .record_no_creation_rollback(next.cancel_before_creation(), f.deadline, || Ok(()))
            .unwrap();
        drop(writer);
        assert_eq!(
            f.observe(&home).unwrap(),
            RegistrationState::RolledBack(second)
        );
        assert_eq!(
            f.open(&home)
                .unwrap()
                .begin(RegistrationState::RolledBack(second), f.deadline)
                .unwrap()
                .generation(),
            second + 1
        );
    }

    #[test]
    fn registration_preserves_pending_when_port_restore_fails() {
        let f = RegistrationFixture::new();
        let home = f.provision().unwrap();
        let mut writer = f.open(&home).unwrap();
        let launch = writer.begin(RegistrationState::Fresh, f.deadline).unwrap();
        let generation = launch.generation();
        let path = home.path().join("windows024-registration.v1");
        let before = fs::read(&path).unwrap();
        let error = writer
            .record_no_creation_rollback(launch.cancel_before_creation(), f.deadline, || {
                Err(io::Error::other("port restore failed"))
            })
            .unwrap_err();
        assert_eq!(error.to_string(), "port restore failed");
        drop(writer);
        assert_eq!(fs::read(path).unwrap(), before);
        assert_eq!(
            f.observe(&home).unwrap(),
            RegistrationState::Pending(generation)
        );
    }

    #[test]
    fn registration_stale_idle_observation_leaves_record_unchanged() {
        let f = RegistrationFixture::new();
        let home = f.provision().unwrap();
        let fresh = f.observe(&home).unwrap();
        let mut writer = f.open(&home).unwrap();
        let first = writer.begin(fresh, f.deadline).unwrap();
        let first_generation = first.generation();
        writer
            .record_no_creation_rollback(first.cancel_before_creation(), f.deadline, || Ok(()))
            .unwrap();
        drop(writer);
        let first_idle = f.observe(&home).unwrap();

        let mut writer = f.open(&home).unwrap();
        let next = writer.begin(first_idle, f.deadline).unwrap();
        let second = next.generation();
        writer
            .record_no_creation_rollback(next.cancel_before_creation(), f.deadline, || Ok(()))
            .unwrap();
        drop(writer);

        let path = home.path().join("windows024-registration.v1");
        let before = fs::read(&path).unwrap();
        for stale in [fresh, first_idle] {
            let mut successor = f.open(&home).unwrap();
            let refusal = successor.begin(stale, f.deadline).unwrap_err();
            assert_eq!(refusal.kind(), io::ErrorKind::PermissionDenied);
            assert_eq!(
                refusal.to_string(),
                "registration changed since idle observation"
            );
            drop(successor);
            assert_eq!(
                fs::read(&path).unwrap(),
                before,
                "stale observation wrote the record"
            );
        }
        assert_eq!(
            f.observe(&home).unwrap(),
            RegistrationState::RolledBack(second)
        );
        let root = f._root.0.clone();
        drop(home);
        drop(f);
        assert!(!root.try_exists().unwrap());
        println!("stale Fresh and RolledBack({first_generation}) refused at RolledBack({second}); exact bytes and fixture cleanup verified");
    }

    #[test]
    fn registration_pending_survives_abrupt_host_exit() {
        const ROOT: &str = "OCXD024_REGISTRATION_TEST_ROOT";
        const INTERRUPTED: i32 = 73;
        if let Some(root) = std::env::var_os(ROOT) {
            let root = PathBuf::from(root);
            let deadline = Instant::now() + Duration::from_secs(5);
            let data = PinnedDirectory::open_private(&root.join("desktop")).unwrap();
            let home = PinnedDirectory::open_private(&root.join("home")).unwrap();
            let program = PinnedDirectory::open(&root.join("program")).unwrap();
            let mut writer = Registration::open(&data, &home, &program, deadline).unwrap();
            assert_eq!(
                writer
                    .begin(RegistrationState::Fresh, deadline)
                    .unwrap()
                    .generation(),
                1
            );
            // Exit with the writer still in scope so only Windows closes its handle.
            process::exit(INTERRUPTED);
        }

        let f = RegistrationFixture::new();
        let home = f.provision().unwrap();
        assert_eq!(f.observe(&home).unwrap(), RegistrationState::Fresh);
        let root = f._root.0.clone();
        let mut host = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "tests::registration_pending_survives_abrupt_host_exit",
            ])
            .env(ROOT, &root)
            .spawn()
            .unwrap();
        let pid = host.id();
        let exit = host.wait().unwrap();
        assert_eq!(
            exit.code(),
            Some(INTERRUPTED),
            "writer did not reach Pending"
        );

        let started = Instant::now();
        let deadline = started + Duration::from_secs(5);
        assert_eq!(
            Registration::observe(&f.data, &home, &f.program, deadline).unwrap(),
            RegistrationState::Pending(1)
        );
        let mut successor = Registration::open(&f.data, &home, &f.program, deadline)
            .expect("the exited writer must have released its handle");
        let refusal = successor
            .begin(RegistrationState::Fresh, deadline)
            .unwrap_err();
        assert_eq!(refusal.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(refusal.to_string(), "unresolved registration");
        let elapsed = started.elapsed();
        assert!(elapsed < Duration::from_secs(5));
        drop(successor);
        assert_eq!(
            Registration::observe(&f.data, &home, &f.program, deadline).unwrap(),
            RegistrationState::Pending(1)
        );
        for path in [
            home.path().join("ocx.pid"),
            home.path().join("runtime-port.json"),
            f.data
                .path()
                .join("manager-state/runtime-port-settings.json"),
        ] {
            assert!(!path.try_exists().unwrap(), "unexpected {path:?}");
        }
        assert!(!tcp_listeners().unwrap().iter().any(|row| row.pid == pid));
        drop(home);
        drop(f);
        assert!(!root.try_exists().unwrap());
        println!("writer pid={pid} exit={exit} pending=1 refusal={refusal} elapsed={elapsed:?} cleanup=verified");
    }

    #[test]
    fn registration_existing_home_is_never_initialized() {
        let f = RegistrationFixture::new();
        let home = create_private_directory(&f.home).unwrap();
        assert_eq!(
            f.observe(&home).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        assert_eq!(
            f.provision().err().unwrap().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read_dir(&f.home).unwrap().count(), 0);
    }

    #[test]
    fn registration_wrong_binding_and_interrupted_bytes_are_refused() {
        let f = RegistrationFixture::new();
        let home = f.provision().unwrap();
        let wrong = create_private_directory(&f._root.0.join("other")).unwrap();
        for (data, program) in [(&wrong, &f.program), (&f.data, &wrong)] {
            let error = Registration::observe(data, &home, program, f.deadline).unwrap_err();
            assert_eq!(error.to_string(), "registration binding mismatch");
        }
        let path = home.path().join("windows024-registration.v1");
        let initial = fs::read(&path).unwrap();
        drop(
            PrivateRecord::create(
                &wrong.path().join("windows024-registration.v1"),
                &initial,
                61,
            )
            .unwrap(),
        );
        assert_eq!(
            f.observe(&wrong).unwrap_err().to_string(),
            "registration binding mismatch"
        );

        let mut interrupted = initial.clone();
        interrupted[45..].fill(0);
        for bytes in [&initial[..60], &interrupted[..]] {
            fs::write(&path, bytes).unwrap();
            assert!(f.observe(&home).is_err());
            assert!(f.open(&home).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
    }

    #[test]
    fn registration_expired_deadline_does_not_touch_home_or_generation() {
        let f = RegistrationFixture::new();
        let expired = Instant::now();
        let error = Registration::provision_home(&f.data, &f.home, &f.program, expired)
            .err()
            .unwrap();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(!f.home.exists());

        let home = f.provision().unwrap();
        let mut writer = f.open(&home).unwrap();
        assert_eq!(
            writer
                .begin(RegistrationState::Fresh, expired)
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
        drop(writer);
        assert_eq!(f.observe(&home).unwrap(), RegistrationState::Fresh);
    }
}
