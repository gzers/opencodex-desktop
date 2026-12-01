use super::{
    paths::create_private_directory, security::denied, CreateSuspendedError, FamilyState,
    FileIdentity, LaunchSpec, OwnedListeners, OwnedRuntime, PinnedDirectory, PrivateRecord,
    ProcessState,
};
use std::{fs, io, mem::size_of, path::Path, time::Instant};

const FILE_NAME: &str = "windows024-registration.v1";
const MAGIC: &[u8; 9] = b"OCX024JR";
const HEADER_LEN: usize = MAGIC.len() + 3 * (size_of::<u32>() + size_of::<u64>());
const STATE_LEN: usize = 2 * size_of::<u64>();
const RECORD_LEN: usize = HEADER_LEN + STATE_LEN;
const MAX_GENERATION: u64 = u64::MAX >> 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegistrationState {
    Fresh,
    Pending(u64),
    RolledBack(u64),
    Closed(u64),
}

/// One creation authorized by a durable Pending record. Moving this into the
/// retained runtime binds its exit to that registration and generation.
#[derive(Debug)]
pub struct PendingLaunch {
    header: [u8; HEADER_LEN],
    home_id: FileIdentity,
    generation: u64,
}

/// In-memory proof that this launch did not create a process. The original
/// startup lock must still be held when the caller uses it after port readback.
#[derive(Debug)]
pub struct NoCreationRollback(PendingLaunch);

#[derive(Debug)]
pub enum RegisteredCreationError {
    InvalidPending(io::Error),
    NotCreated {
        error: io::Error,
        rollback: NoCreationRollback,
    },
    CreatedButUnverified {
        pid: u32,
        admission: io::Error,
        cleanup: io::Result<ProcessState>,
    },
}

impl RegisteredCreationError {
    pub(super) fn from_creation_failure(
        launch: PendingLaunch,
        error: CreateSuspendedError,
    ) -> Self {
        match error {
            CreateSuspendedError::NotCreated(error) => Self::NotCreated {
                error,
                rollback: launch.cancel_before_creation(),
            },
            CreateSuspendedError::CreatedButUnverified {
                pid,
                admission,
                cleanup,
            } => Self::CreatedButUnverified {
                pid,
                admission,
                cleanup,
            },
        }
    }
}

impl PendingLaunch {
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Cancel an intent that has not been passed to process creation.
    pub fn cancel_before_creation(self) -> NoCreationRollback {
        NoCreationRollback(self)
    }

    pub(super) fn home_id(&self) -> FileIdentity {
        self.home_id
    }

    fn matches(&self, record: &[u8; RECORD_LEN], generation: u64) -> bool {
        self.generation == generation && self.header == record[..HEADER_LEN]
    }
}

#[derive(Clone, Copy)]
struct Binding<'a> {
    data: &'a PinnedDirectory,
    home: &'a PinnedDirectory,
    program: &'a PinnedDirectory,
}

impl Binding<'_> {
    fn header(&self) -> io::Result<[u8; HEADER_LEN]> {
        self.data.recheck_private()?;
        self.home.recheck_private()?;
        self.program.recheck()?;
        let mut header = [0; HEADER_LEN];
        let (magic, identities) = header.split_at_mut(MAGIC.len());
        magic.copy_from_slice(MAGIC);
        let (identities, _) = identities.as_chunks_mut::<12>();
        for (directory, slot) in [self.data, self.home, self.program]
            .into_iter()
            .zip(identities)
        {
            let id = directory.identity();
            slot[..4].copy_from_slice(&id.volume.to_le_bytes());
            slot[4..].copy_from_slice(&id.index.to_le_bytes());
        }
        Ok(header)
    }
}

/// The caller holds the HOME startup lock across transitions and side effects.
/// The record is bound to pinned directories and the current user's private
/// ACL. Its format detects interrupted writes, not deliberate replay by that user.
pub struct Registration<'a> {
    binding: Binding<'a>,
    record: PrivateRecord,
}

impl<'a> Registration<'a> {
    /// For the authoritative first HOME creation path only. An existing HOME
    /// with a missing or invalid record never gets a new initial state.
    pub fn provision_home(
        data: &PinnedDirectory,
        path: &Path,
        program: &PinnedDirectory,
        deadline: Instant,
    ) -> io::Result<PinnedDirectory> {
        check_deadline(deadline)?;
        data.recheck_private()?;
        program.recheck()?;
        let home = create_private_directory(path)?;
        let header = Binding {
            data,
            home: &home,
            program,
        }
        .header()?;
        let initial = encode(&header, RegistrationState::Fresh);
        check_deadline(deadline)?;
        let mut record = PrivateRecord::create(&path.join(FILE_NAME), &initial, RECORD_LEN)?;
        if record.read()? != initial {
            return Err(denied("registration initialization readback mismatch"));
        }
        check_deadline(deadline)?;
        Ok(home)
    }

    pub fn observe(
        data: &'a PinnedDirectory,
        home: &'a PinnedDirectory,
        program: &'a PinnedDirectory,
        deadline: Instant,
    ) -> io::Result<RegistrationState> {
        check_deadline(deadline)?;
        let binding = Binding {
            data,
            home,
            program,
        };
        let record = PrivateRecord::open(&home.path().join(FILE_NAME), RECORD_LEN)?;
        Self { binding, record }
            .snapshot(deadline)
            .map(|(_, state)| state)
    }

    pub fn open(
        data: &'a PinnedDirectory,
        home: &'a PinnedDirectory,
        program: &'a PinnedDirectory,
        deadline: Instant,
    ) -> io::Result<Self> {
        check_deadline(deadline)?;
        let binding = Binding {
            data,
            home,
            program,
        };
        let record = PrivateRecord::open_writable(&home.path().join(FILE_NAME), RECORD_LEN)?;
        let mut registration = Self { binding, record };
        registration.snapshot(deadline)?;
        Ok(registration)
    }

    /// Revalidate the observed idle state and generation while the caller
    /// still holds the HOME startup lock, before any startup side effects.
    pub fn begin(
        &mut self,
        observed: RegistrationState,
        deadline: Instant,
    ) -> io::Result<PendingLaunch> {
        let (bytes, state) = self.snapshot(deadline)?;
        let generation = match state {
            RegistrationState::Fresh => 1,
            RegistrationState::RolledBack(generation) | RegistrationState::Closed(generation) => {
                generation + 1
            }
            RegistrationState::Pending(_) => return Err(denied("unresolved registration")),
        };
        if state != observed {
            return Err(denied("registration changed since idle observation"));
        }
        if generation > MAX_GENERATION {
            return Err(denied("registration generation exhausted"));
        }
        self.write(&bytes, RegistrationState::Pending(generation), deadline)?;
        Ok(self.launch(&bytes, generation))
    }

    pub fn create_suspended(
        &mut self,
        launch: PendingLaunch,
        spec: LaunchSpec<'_>,
        deadline: Instant,
    ) -> Result<OwnedRuntime, RegisteredCreationError> {
        let pending = self
            .pending_bytes(launch.generation(), deadline)
            .map_err(RegisteredCreationError::InvalidPending)?;
        if !launch.matches(&pending, launch.generation()) {
            return Err(RegisteredCreationError::InvalidPending(denied(
                "launch belongs to a different registration",
            )));
        }
        OwnedRuntime::create_registered_suspended(spec, launch, deadline)
    }

    /// Validate the pending generation before restoring and reading back the
    /// port preimage. The caller retains the original HOME startup lock.
    pub fn record_no_creation_rollback(
        &mut self,
        rollback: NoCreationRollback,
        deadline: Instant,
        restore_port: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        let launch = rollback.0;
        let generation = launch.generation();
        let pending = self.pending_bytes(generation, deadline)?;
        if !launch.matches(&pending, generation) {
            return Err(denied("rollback belongs to a different registration"));
        }
        restore_port()?;
        self.write(
            &pending,
            RegistrationState::RolledBack(generation),
            deadline,
        )
    }

    /// The caller supplies the retained runtime and listener snapshot for this
    /// generation. Exit 75 leaves the generation unresolved for replacement.
    pub fn record_normal_exit(
        &mut self,
        generation: u64,
        runtime: &mut OwnedRuntime,
        original: &OwnedListeners,
        service_port: u16,
        deadline: Instant,
    ) -> io::Result<FamilyState> {
        let (exited, pending) =
            self.verify_pending_exit(generation, runtime, original, service_port, 0, deadline)?;
        self.write(&pending, RegistrationState::Closed(generation), deadline)?;
        Ok(exited)
    }

    /// Under the HOME startup lock, the retained owner supplies the generation
    /// captured when this runtime was created. Reserve its replacement before
    /// any creation side effects, keeping the HOME Pending across the handoff.
    pub fn begin_replacement(
        &mut self,
        generation: u64,
        runtime: &mut OwnedRuntime,
        original: &OwnedListeners,
        service_port: u16,
        deadline: Instant,
    ) -> io::Result<PendingLaunch> {
        let (_, pending) =
            self.verify_pending_exit(generation, runtime, original, service_port, 75, deadline)?;
        let next = generation + 1;
        if next > MAX_GENERATION {
            return Err(denied("registration generation exhausted"));
        }
        runtime.claim_restart_exit()?;
        self.write(&pending, RegistrationState::Pending(next), deadline)?;
        Ok(self.launch(&pending, next))
    }

    fn launch(&self, record: &[u8; RECORD_LEN], generation: u64) -> PendingLaunch {
        PendingLaunch {
            header: record[..HEADER_LEN].try_into().unwrap(),
            home_id: self.binding.home.identity(),
            generation,
        }
    }

    fn verify_pending_exit(
        &mut self,
        generation: u64,
        runtime: &mut OwnedRuntime,
        original: &OwnedListeners,
        service_port: u16,
        code: u32,
        deadline: Instant,
    ) -> io::Result<(FamilyState, [u8; RECORD_LEN])> {
        if runtime.binding().home_id != self.binding.home.identity() {
            return Err(denied("runtime HOME differs from registration"));
        }
        let pending = self.pending_bytes(generation, deadline)?;
        if !runtime
            .pending_launch()
            .is_some_and(|launch| launch.matches(&pending, generation))
        {
            return Err(denied("runtime does not own this registration generation"));
        }
        let exited = runtime.verify_exit_readback(original, service_port, code, deadline)?;
        runtime_records_absent(self.binding.home.path())?;
        let pending = self.pending_bytes(generation, deadline)?;
        Ok((exited, pending))
    }

    fn pending_bytes(
        &mut self,
        generation: u64,
        deadline: Instant,
    ) -> io::Result<[u8; RECORD_LEN]> {
        let (bytes, state) = self.snapshot(deadline)?;
        if state != RegistrationState::Pending(generation) {
            return Err(denied("registration generation does not match"));
        }
        Ok(bytes)
    }

    fn snapshot(&mut self, deadline: Instant) -> io::Result<([u8; RECORD_LEN], RegistrationState)> {
        check_deadline(deadline)?;
        let bytes = self
            .record
            .read()?
            .try_into()
            .map_err(|_| denied("registration length mismatch"))?;
        let header = self.binding.header()?;
        let state = decode(&bytes, &header)?;
        check_deadline(deadline)?;
        Ok((bytes, state))
    }

    fn write(
        &mut self,
        previous: &[u8; RECORD_LEN],
        next: RegistrationState,
        deadline: Instant,
    ) -> io::Result<()> {
        let header = self.binding.header()?;
        let mut invalid = *previous;
        invalid[HEADER_LEN..].fill(0);
        check_deadline(deadline)?;
        // Invalidate durably before installing another generation. A torn
        // write cannot mix the old terminal state with the new generation.
        self.record.overwrite_verified(previous, &invalid)?;
        check_deadline(deadline)?;
        self.record
            .overwrite_verified(&invalid, &encode(&header, next))?;
        self.binding.header()?;
        check_deadline(deadline)
    }
}

pub fn runtime_records_absent(home: &Path) -> io::Result<()> {
    for name in ["runtime-port.json", "ocx.pid"] {
        match fs::symlink_metadata(home.join(name)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
            Ok(_) => return Err(denied("official runtime record still present")),
        }
    }
    Ok(())
}

fn encode(header: &[u8; HEADER_LEN], state: RegistrationState) -> [u8; RECORD_LEN] {
    let value = match state {
        RegistrationState::Fresh => 0,
        RegistrationState::Pending(generation) => (generation << 2) | 1,
        RegistrationState::RolledBack(generation) => (generation << 2) | 2,
        RegistrationState::Closed(generation) => (generation << 2) | 3,
    };
    let mut record = [0; RECORD_LEN];
    record[..HEADER_LEN].copy_from_slice(header);
    record[HEADER_LEN..HEADER_LEN + 8].copy_from_slice(&value.to_le_bytes());
    record[HEADER_LEN + 8..].copy_from_slice(&(!value).to_le_bytes());
    record
}

fn decode(record: &[u8; RECORD_LEN], header: &[u8; HEADER_LEN]) -> io::Result<RegistrationState> {
    if record[..HEADER_LEN] != *header {
        return Err(denied("registration binding mismatch"));
    }
    let value = u64::from_le_bytes(record[HEADER_LEN..HEADER_LEN + 8].try_into().unwrap());
    if record[HEADER_LEN + 8..] != (!value).to_le_bytes() {
        return Err(denied("incomplete registration write"));
    }
    match (value >> 2, value & 3) {
        (0, 0) => Ok(RegistrationState::Fresh),
        (0, _) | (_, 0) => Err(denied("invalid registration generation")),
        (generation, 1) => Ok(RegistrationState::Pending(generation)),
        (generation, 2) => Ok(RegistrationState::RolledBack(generation)),
        (generation, _) => Ok(RegistrationState::Closed(generation)),
    }
}

fn check_deadline(deadline: Instant) -> io::Result<()> {
    if Instant::now() >= deadline {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "registration deadline",
        ));
    }
    Ok(())
}
