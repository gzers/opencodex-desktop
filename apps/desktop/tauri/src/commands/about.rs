//! 关于页命令：只做 DTO 投影与受控来源编排，不访问文件或进程细节。

use std::sync::{Arc, Mutex};

use crate::errors::{AppError, AppResult};
use crate::modules::about::{OfficialProjectFacts, OfficialVersionSource};
use crate::state::SharedOfficialVersionSource;
use crate::types::about::{AboutAppDto, OfficialProjectDto};

#[tauri::command]
pub fn app_about(app: tauri::AppHandle) -> AppResult<AboutAppDto> {
    Ok(AboutAppDto {
        name: app.package_info().name.clone(),
        version: app.package_info().version.to_string(),
        identifier: app.config().identifier.clone(),
        platform: crate::infrastructure::platform::platform_label().into(),
        framework: "Tauri v2".into(),
        license: "MIT License".into(),
    })
}

#[tauri::command]
pub async fn official_project_facts(
    source: tauri::State<'_, SharedOfficialVersionSource>,
    runtime: tauri::State<'_, std::sync::Arc<crate::modules::runtime::RuntimeHandle>>,
    data: tauri::State<'_, crate::state::SharedDataRoot>,
) -> AppResult<OfficialProjectDto> {
    let source = source.inner().clone();
    let runtime = runtime.inner().clone();
    let data = data.0.clone();
    super::run_readonly("observe official project version", move || {
        if runtime.uses_versioned_programs() {
            let observed = crate::modules::runtime::version_facts::observe(
                runtime.installation_root(),
                &data,
            )?;
            return Ok(OfficialProjectDto {
                display_name: "OpenCodex".into(),
                version: observed.disk_version,
                raw_version: String::new(),
                truncated: false,
            });
        }
        let facts = official_project_facts_with_source(&source)?;
        // Explicit non-versioned providers retain their previous accounting.
        // Production versioned observation above is strictly read-only.
        if let Some(version) = facts.version.as_deref() {
            runtime.record_resolved_version(version);
        }
        Ok(facts)
    })
    .await
}

pub fn official_project_facts_with_source<S: OfficialVersionSource + ?Sized>(
    source: &Arc<Mutex<S>>,
) -> AppResult<OfficialProjectDto> {
    let guard = source.lock().map_err(|_poisoned| AppError::NotConfigured)?;
    Ok(OfficialProjectFacts::run(&*guard)?.into())
}

/// 远端元数据查询：并发调用复用结果，落盘缓存与退避，不安装。
#[tauri::command]
pub async fn official_remote_latest(
    trigger: Option<crate::commands::event_delivery::QueryTrigger>,
    app: tauri::AppHandle,
) -> AppResult<crate::modules::about::remote::OfficialRemoteLatest> {
    run_panel_query_owned(
        crate::infrastructure::storage_writers::global(),
        move || official_remote_latest_owned(trigger, app),
    )
    .await
}

async fn run_panel_query_owned<T, F, Fut>(
    gate: Arc<crate::infrastructure::storage_writers::WriterGate>,
    task: F,
) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = AppResult<T>> + Send + 'static,
{
    // Reuse the manager's admitted query owner: metadata, durable completion and
    // terminal delivery belong to the worker, not to the disconnected observer.
    super::update::run_check_owned(gate, "panel update check", task).await
}

async fn official_remote_latest_owned(
    trigger: Option<crate::commands::event_delivery::QueryTrigger>,
    app: tauri::AppHandle,
) -> AppResult<crate::modules::about::remote::OfficialRemoteLatest> {
    use crate::commands::update_schedule::{self, SharedPanelQuery};
    use crate::modules::update::schedule::Target;
    use std::sync::atomic::Ordering;
    use tauri::Manager;
    let gate = app.state::<SharedPanelQuery>();
    let sequence = gate.1.load(Ordering::Acquire);
    let mut query = gate.0.lock().await;
    if query.sequence != sequence {
        return query.completed_result();
    }
    if app
        .state::<crate::state::SharedRuntimeInstall>()
        .is_running()
    {
        return Err(AppError::NotConfigured);
    }
    let reserve_app = app.clone();
    let (query_root, identity) = crate::commands::run_blocking("reserve panel query", move || {
        let root = update_schedule::reserve(&reserve_app, Target::Panel)?;
        let identity = crate::commands::event_delivery::prepare(
            &root,
            "panel-check-failed",
            crate::modules::notifications::registry::Channel::Official,
            crate::modules::runtime::OFFICIAL_PACKAGE.as_bytes(),
        );
        Ok((root, identity))
    })
    .await?;
    let result = query_panel_metadata(&app).await;
    let succeeded = result.is_ok();
    let commit_app = app.clone();
    commit_panel_query_result(&mut query, &gate.1, result, move |value| async move {
        crate::commands::run_blocking("commit panel query", move || {
            update_schedule::complete(&commit_app, &query_root, Target::Panel, value.as_ref())?;
            crate::commands::event_delivery::publish(
                &commit_app,
                &query_root,
                if succeeded {
                    "panel-check-succeeded"
                } else {
                    "panel-check-failed"
                },
                identity,
                trigger.unwrap_or_default().into(),
            );
            Ok(())
        })
        .await
    })
    .await
}

async fn commit_panel_query_result<F, Fut>(
    query: &mut crate::commands::update_schedule::PanelQuery,
    sequence: &std::sync::atomic::AtomicU64,
    result: AppResult<crate::modules::about::remote::OfficialRemoteLatest>,
    commit: F,
) -> AppResult<crate::modules::about::remote::OfficialRemoteLatest>
where
    F: FnOnce(Option<crate::modules::about::remote::OfficialRemoteLatest>) -> Fut,
    Fut: std::future::Future<Output = AppResult<()>>,
{
    // Await the durable completion before releasing any result to waiters.
    // Publish failure as a completed attempt too, so already waiting callers
    // neither expose old success nor silently start a duplicate metadata query.
    let next_value = result.as_ref().ok().cloned();
    let completed = match commit(next_value.clone()).await {
        Ok(()) => {
            query.value = next_value;
            result
        }
        Err(error) => Err(error),
    };
    query.error = completed.as_ref().err().cloned();
    query.sequence = query.sequence.wrapping_add(1);
    sequence.store(query.sequence, std::sync::atomic::Ordering::Release);
    completed
}

#[cfg(test)]
#[path = "about_query_ownership_tests.rs"]
mod query_ownership_tests;

async fn query_panel_metadata(
    app: &tauri::AppHandle,
) -> AppResult<crate::modules::about::remote::OfficialRemoteLatest> {
    use tauri::Manager;
    let Some(home) = app.try_state::<crate::state::SharedHomeDir>() else {
        return Err(AppError::NotConfigured);
    };
    let runtime = app
        .state::<std::sync::Arc<crate::modules::runtime::RuntimeHandle>>()
        .inner()
        .clone();
    let mut environment =
        crate::modules::preferences::network_environment_for_app(app, home.0.clone());
    let npm_policy = crate::modules::preferences::http_options_for_app(app);
    let working = home.0.clone();
    let cache = app
        .state::<crate::state::SharedDataRoot>()
        .0
        .join("cache/npm");
    let logs = app
        .state::<crate::state::SharedDataRoot>()
        .0
        .join("logs/runtime-query");
    crate::commands::run_blocking("query panel metadata", move || {
        crate::modules::network_defaults::npm_proxy::Snapshot::capture(npm_policy.0, npm_policy.1)?
            .apply_environment(&mut environment);
        crate::commands::runtime::query_runtime_remote_latest(
            &runtime,
            &working,
            &cache,
            &logs,
            &environment,
            "latest",
        )
    })
    .await
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeVersionFacts {
    pub disk: crate::modules::runtime::version_facts::DiskFacts,
    pub running: Option<crate::infrastructure::attested_status::RunningVersion>,
    pub running_state: &'static str,
}
#[tauri::command]
pub async fn runtime_version_facts(
    runtime: tauri::State<'_, Arc<crate::modules::runtime::RuntimeHandle>>,
    data: tauri::State<'_, crate::state::SharedDataRoot>,
    context: tauri::State<'_, crate::state::SharedProcessContext>,
) -> AppResult<RuntimeVersionFacts> {
    let i = runtime.installation_root().to_path_buf();
    let d = data.0.clone();
    let h = context.opencodex_home.clone();
    let before_i = i.clone();
    let before_d = d.clone();
    let before = super::run_readonly("observe actual runtime disk version", move || {
        crate::modules::runtime::version_facts::observe(&before_i, &before_d)
    })
    .await?;
    let running = crate::infrastructure::attested_status::running_version(h).await;
    let after = super::run_readonly("recheck runtime version context", move || {
        crate::modules::runtime::version_facts::observe(&i, &d)
    })
    .await?;
    if before.confirmation_digest != after.confirmation_digest {
        return Err(AppError::NotConfigured);
    }
    let (running, running_state) = match running {
        Ok(Some(r)) => (Some(r), "attested"),
        Ok(None) => (None, "no_record"),
        Err(_) => (None, "unavailable"),
    };
    Ok(RuntimeVersionFacts {
        disk: after,
        running,
        running_state,
    })
}
