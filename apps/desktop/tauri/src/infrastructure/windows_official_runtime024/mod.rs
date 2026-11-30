//! Windows facts for an unchanged official runtime. These process-local Rust
//! types are not an IPC or persisted schema.
//!
//! The shared caller owns official package admission, HMAC/ready verification,
//! serialization, recovery policy, and the original 30/5/10-second deadlines.
//! Failed Win32 observations remain errors; absence is never inferred from them.
#![cfg(windows)]

mod listeners;
mod paths;
mod process;
#[allow(
    dead_code,
    reason = "production callers await the HOME provisioning and held-lock rollback interfaces"
)]
mod registration;
mod security;

#[allow(
    unused_imports,
    reason = "standalone native proof inspects surviving listener rows"
)]
pub use listeners::listener_exit_readback;
#[allow(unused_imports, reason = "used by the Desktop lifecycle")]
pub use listeners::tcp_listeners;
#[allow(
    unused_imports,
    reason = "standalone native proof inspects listener families"
)]
pub use listeners::ListenerFamily;
pub use listeners::OwnedListeners;
#[allow(
    unused_imports,
    reason = "standalone native proof creates private fixture directories"
)]
pub use paths::create_private_directory;
pub use paths::{FileIdentity, PinnedDirectory, PrivateRecord};
#[allow(unused_imports, reason = "used by the Desktop lifecycle")]
pub use process::require_images_idle;
pub use process::{
    CreateSuspendedError, FamilyState, LaunchSpec, OwnedRuntime, ProcessIdentity, ProcessState,
};
pub use registration::runtime_records_absent;
#[allow(
    unused_imports,
    reason = "native registration is exercised by the standalone regression"
)]
pub use registration::{
    NoCreationRollback, PendingLaunch, RegisteredCreationError, Registration, RegistrationState,
};
pub use security::{current_identity, TokenIdentity};
