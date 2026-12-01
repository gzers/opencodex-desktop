use crate::{
    errors::AppResult,
    modules::{
        process::{LifecycleAction, LifecycleResult, ProcessCommand},
        runtime::official_lifecycle024::ActionWindow,
    },
    state::ProcessContext,
};
use std::path::Path;

/// Invoked by the same public command path used by GUI/tray/IPC. No legacy
/// recovery-owner scan or old desktop_lifetime fallback is used for official024.
pub(crate) fn execute(
    command: &ProcessCommand,
    context: &ProcessContext,
    data: &Path,
    window: ActionWindow,
) -> AppResult<LifecycleResult> {
    let mut command = command.clone();
    command.environment.home = Some(context.working_directory.clone().into_os_string());
    crate::infrastructure::windows_official_lifecycle024::execute_with_port_selection(
        &context.runtime,
        &command,
        data,
        window,
        saved_port_home(command.action, &context.opencodex_home),
    )
}

fn saved_port_home(action: LifecycleAction, home: &Path) -> Option<&Path> {
    matches!(action, LifecycleAction::Start | LifecycleAction::Restart).then_some(home)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn team88_restart_selects_ports_from_the_same_home_as_start() {
        let home = Path::new(r"C:/fixture/managed");
        assert_eq!(saved_port_home(LifecycleAction::Start, home), Some(home));
        assert_eq!(saved_port_home(LifecycleAction::Restart, home), Some(home));
        assert_eq!(saved_port_home(LifecycleAction::Stop, home), None);
    }
}
