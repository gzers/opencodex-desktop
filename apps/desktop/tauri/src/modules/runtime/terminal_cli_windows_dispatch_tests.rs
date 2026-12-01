use super::*;
use serde_json::{json, Value};
use std::{os::windows::ffi::OsStringExt, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::windows::named_pipe::{NamedPipeServer, ServerOptions},
};

fn argv(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

/// Requires an extracted, unmodified Windows release runtime, including Node
/// and Bun. All user state is under the temporary fixture.
#[test]
#[ignore = "requires OCX_TEST_OFFICIAL_RUNTIME pointing at the fixed 2.99.0 runtime"]
fn official_read_streams_and_exits_match_published_launcher() {
    let root = PathBuf::from(std::env::var_os("OCX_TEST_OFFICIAL_RUNTIME").unwrap());
    let paths = program_layout::RuntimeVersionPaths {
        node: root.join("node/node.exe"),
        bun: root.join("bun/bun.exe"),
        package_root: root.join("opencodex"),
        version_root: root.clone(),
        npm: root.join("node/npm.cmd"),
    };
    let package = paths
        .package_root
        .join(crate::modules::runtime::install::PACKAGE_SUBPATH);
    let manifest: Value =
        serde_json::from_slice(&fs::read(package.join("package.json")).unwrap()).unwrap();
    assert_eq!(manifest["version"], "2.99.0");
    let tmp = tempfile::tempdir().unwrap();
    let c = context(tmp.path());
    fs::create_dir_all(&c.user_profile).unwrap();
    fs::create_dir_all(&c.opencodex_home).unwrap();
    let config = c.opencodex_home.join("config.json");
    for (contents, forms) in [
        (
            r#"{"port":38241}"#,
            vec![
                vec![],
                vec!["--help", "--all"],
                vec!["--version"],
                vec!["status"],
                vec!["status", "--json"],
                vec!["resolve"],
                vec!["resolve", "--json"],
                vec!["config", "get", "port"],
                vec!["config", "get", "port", "--json"],
            ],
        ),
        (
            "{",
            vec![
                vec!["resolve", "--json"],
                vec!["config", "get", "port", "--json"],
            ],
        ),
    ] {
        fs::write(&config, contents).unwrap();
        for words in forms {
            let words = argv(&words);
            let Route::OfficialRead(args) = classify(&words).unwrap() else {
                panic!("expected read")
            };
            let mut read = official_read_command(&c, &paths, args);
            let reference = Command::new(&paths.node)
                .env_clear()
                .envs(read.get_envs().filter_map(|(k, v)| v.map(|v| (k, v))))
                .env("OPENCODEX_BUN_PATH", &paths.bun)
                .current_dir(&paths.package_root)
                .arg(package.join("bin/ocx.mjs"))
                .args(args)
                .output()
                .unwrap();
            let actual = read.output().unwrap();
            assert_eq!(
                reference.status.code(),
                Some(if contents == "{" { 1 } else { 0 }),
                "{words:?}: {}",
                String::from_utf8_lossy(&reference.stderr)
            );
            assert_eq!(
                actual.status,
                reference.status,
                "{words:?}: {}",
                String::from_utf8_lossy(&actual.stderr)
            );
            assert_eq!(actual.stdout, reference.stdout, "{words:?} stdout");
            assert_eq!(actual.stderr, reference.stderr, "{words:?} stderr");
            assert_eq!(fs::read(&config).unwrap(), contents.as_bytes());
        }
    }
}

#[test]
fn allowlist_matches_whole_official_argv() {
    for words in [
        vec![],
        vec!["help"],
        vec!["-h"],
        vec!["--help"],
        vec!["help", "--all"],
        vec!["-h", "--all"],
        vec!["--help", "--all"],
        vec!["version"],
        vec!["--version"],
        vec!["-v"],
        vec!["status"],
        vec!["status", "--json"],
        vec!["resolve"],
        vec!["resolve", "--json"],
        vec!["config", "get", "port"],
        vec!["config", "get", "port", "--json"],
    ] {
        let args = argv(&words);
        assert_eq!(classify(&args).unwrap(), Route::OfficialRead(&args));
        let mut extra = args;
        extra.push("junk".into());
        assert!(classify(&extra).is_err());
    }
    for command in [IpcCommand::Start, IpcCommand::Stop, IpcCommand::Restart] {
        assert_eq!(
            classify(&argv(&[command.as_str()])).unwrap(),
            Route::Lifecycle(command)
        );
    }
}

#[test]
fn rejects_mutations_aliases_ambiguous_options_and_invalid_utf16() {
    for words in [
        vec!["ensure"],
        vec!["gui"],
        vec!["codex"],
        vec!["codex-shim", "status"],
        vec!["service", "start"],
        vec!["sync"],
        vec!["link"],
        vec!["update", "--help"],
        vec!["internal"],
        vec!["__refresh-version"],
        vec!["config", "set", "port", "10000"],
        vec!["config", "get", "secret"],
        vec!["start", "--port", "1"],
        vec!["restart", "--"],
        vec!["stop", "--json"],
        vec!["--json", "status"],
        vec!["status", "--json", "--json"],
        vec!["START"],
        vec![""],
        vec!["help", "start"],
        vec!["version", "--"],
        vec!["--version", "&"],
        vec!["resolve --json"],
    ] {
        assert!(classify(&argv(&words)).is_err(), "{words:?}");
    }
    assert!(classify(&["status".into(), OsString::from_wide(&[0xd800])]).is_err());
}

fn context(root: &Path) -> Context {
    Context {
        user_profile: root.join("profile"),
        desktop_root: root.join("desk top"),
        opencodex_home: root.join("用户 home"),
        program_root: root.join("program"),
        manager_executable: std::env::current_exe().unwrap(),
    }
}

fn request(command: IpcCommand, deadline_tick_ms: u64) -> IpcRequest {
    tray_request(&context(Path::new(r"C:\test")), command, deadline_tick_ms).unwrap()
}

#[test]
fn launcher_delay_spends_the_original_native_action_budget() {
    use std::ffi::OsStr;
    let launched = Some(OsStr::new("10000"));
    for (command, budget_ms) in [
        (IpcCommand::Start, 30000),
        (IpcCommand::Restart, 30000),
        (IpcCommand::Stop, 10000),
    ] {
        let expiry = 10000 + budget_ms;
        assert_eq!(invocation_deadline(command, 10000, None), Ok(expiry));
        assert_eq!(
            invocation_deadline(command, expiry - 1, launched),
            Ok(expiry)
        );
        assert_eq!(
            invocation_deadline(command, expiry, launched),
            Err(IpcErrorCode::Timeout)
        );
    }
    for invalid in ["10001", "", "+9999", "-1", "18446744073709551616"] {
        assert_eq!(
            invocation_deadline(IpcCommand::Start, 10000, Some(OsStr::new(invalid))),
            Err(IpcErrorCode::ValidationFailed)
        );
    }
}

fn server() -> (String, NamedPipeServer) {
    let name = format!(r"\\.\pipe\ocx-cli-test-{}", uuid::Uuid::new_v4());
    let pipe = ServerOptions::new()
        .first_pipe_instance(true)
        .reject_remote_clients(true)
        .create(&name)
        .unwrap();
    (name, pipe)
}

async fn received(stream: &mut (impl tokio::io::AsyncRead + Unpin)) -> Value {
    let size = stream.read_u64().await.unwrap();
    assert!((1..=MAX_IPC_FRAME_BYTES as u64).contains(&size));
    let mut bytes = vec![0; size as usize];
    stream.read_exact(&mut bytes).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn authenticated_pipe_receives_one_bound_request_and_returns_its_result() {
    for (command, status) in [
        (IpcCommand::Start, "started"),
        (IpcCommand::Stop, "stopped"),
        (IpcCommand::Restart, "restarted"),
    ] {
        let now = crate::modules::ipc::windows_boot_tick_ms();
        let budget = if command == IpcCommand::Stop {
            10000
        } else {
            30000
        };
        let launched = now.saturating_sub(budget - 3000);
        let deadline =
            invocation_deadline(command, now, Some(&OsString::from(launched.to_string()))).unwrap();
        let request = request(command, deadline);
        let (name, mut pipe) = server();
        let peer = async {
            pipe.connect().await.unwrap();
            let frame = received(&mut pipe).await;
            assert_eq!(
                frame,
                json!({"request_id":request.request_id,"command":command.as_str(),"args":{"desktop_root":r"C:\test\desk top","opencodex_home":r"C:\test\用户 home", "deadline_tick_ms":(launched+budget).to_string()},"confirm":true,"contract_version":1})
            );
            uuid::Uuid::parse_str(request.request_id.strip_prefix("req_").unwrap()).unwrap();
            let reply = json!({"request_id":request.request_id,"ok":true,"data":{"status":status},"error":null}).to_string();
            pipe.write_u64(reply.len() as u64).await.unwrap();
            pipe.write_all(reply.as_bytes()).await.unwrap();
        };
        let exe = std::env::current_exe().unwrap();
        let ((), result) = tokio::join!(peer, send_to_tray(&name, &exe, &request,));
        assert_eq!(result, Ok(json!({"status":status})));
    }
}

#[tokio::test]
async fn wrong_server_executable_receives_zero_request_bytes() {
    let (name, mut pipe) = server();
    let other = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/cmd.exe");
    let request = request(
        IpcCommand::Start,
        crate::modules::ipc::windows_boot_tick_ms() + 2000,
    );
    let peer = async {
        pipe.connect().await.unwrap();
        assert!(pipe.read_u8().await.is_err());
    };
    let ((), result) = tokio::time::timeout(Duration::from_secs(3), async {
        tokio::join!(peer, send_to_tray(&name, &other, &request,))
    })
    .await
    .unwrap();
    assert_eq!(result, Err(IpcErrorCode::AccessDenied));
}

#[tokio::test]
async fn partial_response_times_out_and_absent_tray_fails_closed() {
    let (name, mut pipe) = server();
    let delayed_request = request(
        IpcCommand::Restart,
        crate::modules::ipc::windows_boot_tick_ms() + 200,
    );
    let exe = std::env::current_exe().unwrap();
    let peer = async {
        pipe.connect().await.unwrap();
        received(&mut pipe).await;
        pipe.write_all(&[0; 3]).await.unwrap();
    };
    let ((), result) = tokio::time::timeout(Duration::from_secs(3), async {
        tokio::join!(peer, send_to_tray(&name, &exe, &delayed_request))
    })
    .await
    .unwrap();
    assert_eq!(result, Err(IpcErrorCode::Timeout));
    drop(pipe);
    assert_eq!(
        send_to_tray(
            &name,
            &exe,
            &request(
                IpcCommand::Restart,
                crate::modules::ipc::windows_boot_tick_ms() + 1000
            ),
        )
        .await,
        Err(IpcErrorCode::InstanceOffline)
    );
}

#[tokio::test]
async fn elapsed_budget_and_oversized_binding_send_no_request() {
    let mut request = request(
        IpcCommand::Start,
        crate::modules::ipc::windows_boot_tick_ms(),
    );
    let (name, pipe) = server();
    let exe = std::env::current_exe().unwrap();
    assert_eq!(
        send_to_tray(&name, &exe, &request).await,
        Err(IpcErrorCode::Timeout)
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(25), pipe.connect())
            .await
            .is_err()
    );
    request
        .args
        .insert("desktop_root".into(), "a".repeat(MAX_IPC_FRAME_BYTES));
    let (mut client, mut peer) = tokio::io::duplex(128);
    assert_eq!(
        exchange(&mut client, &request).await,
        Err(IpcErrorCode::ValidationFailed)
    );
    drop(client);
    assert!(peer.read_u8().await.is_err());
}

#[tokio::test]
async fn validates_frame_length_correlation_result_and_error_before_reporting_success() {
    let request = request(
        IpcCommand::Stop,
        crate::modules::ipc::windows_boot_tick_ms() + 1000,
    );
    let invalid = IpcErrorCode::ValidationFailed;
    let error = json!({"code":"target_state_conflict","message":"untrusted text"});
    for (payload, expected) in [
        (
            json!({"request_id":"wrong","ok":true,"data":{"status":"stopped"}}),
            invalid,
        ),
        (
            json!({"request_id":request.request_id,"ok":true,"data":{"status":"started"}}),
            invalid,
        ),
        (
            json!({"request_id":request.request_id,"ok":true,"data":{"status":"stopped"},"error":error}),
            invalid,
        ),
        (
            json!({"request_id":request.request_id,"ok":false,"error":{"code":"invented","message":"x"}}),
            invalid,
        ),
        (
            json!({"request_id":request.request_id,"ok":false,"error":error}),
            IpcErrorCode::TargetStateConflict,
        ),
    ] {
        let (mut client, mut peer) = tokio::io::duplex(1024);
        let reply = payload.to_string();
        peer.write_u64(reply.len() as u64).await.unwrap();
        peer.write_all(reply.as_bytes()).await.unwrap();
        assert_eq!(exchange(&mut client, &request).await, Err(expected));
    }
    for (size, bytes, expected) in [
        (u64::MAX, &[][..], invalid),
        (0, &[], invalid),
        (1, b"!", invalid),
        (8, b"{", IpcErrorCode::ExecutionFailed),
    ] {
        let (mut client, mut peer) = tokio::io::duplex(1024);
        peer.write_u64(size).await.unwrap();
        peer.write_all(bytes).await.unwrap();
        peer.shutdown().await.unwrap();
        assert_eq!(exchange(&mut client, &request).await, Err(expected));
    }
}
