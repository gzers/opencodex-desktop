# TEAM88 Windows 显式端口设置锁回归

accepted:false

待证伪判断为显式端口 Start 与保存端口 Start 在同一个设置目标上协调。有其它宿主持锁时，显式端口 Start 应在原 3 秒锁预算内返回 `TargetLockTimeout`，且不写设置、不创建进程或监听、不留下启动回执。修复前基线为 `94f67696a5c31b24e2949adc59c01dc85d2dc766`，修复源码为 `bc128e5ddfebfaddd877ea4cdebb830c5775d828`。两次均使用固定官方 2.99 测试输入（manifest SHA-256 `42539a22dde96977d7575077d3e27e4537fe2794a46c07c565a73cedb7a11a1a`）。

| 阶段 | 退出码 | Start 实测 | 副作用 |
| --- | ---: | --- | --- |
| 修复前 | 101 | 3,345 ms，返回 `windows024_owner_unknown`。首个失败断言预期 `TargetLockTimeout { timeout_ms: 3000 }`。显式端口分支跳过设置锁，在查询 PID 20144 的镜像时收到 Win32 5。 | 端口设置文件未生成，原夹具锁保留，无新增子进程、监听或启动日志。 |
| 修复后 | 0 | 3,002 ms，返回 `TargetLockTimeout { timeout_ms: 3000 }`。1 passed，0 failed。 | 端口设置文件未生成，原夹具锁保留，无新增子进程、监听或启动日志。 |

```powershell
. test/windows024-native/msvc-env.ps1 -RustRoot 'D:/Users/15119/WorkSpace/Code/tools/opencodex-desktop/.toolchain' -Tools 'D:/Users/15119/WorkSpace/Code/tools/opencodex-desktop/.toolchain/msvc-w1c/msvc'
$env:CARGO_TARGET_DIR = 'C:/Users/15119/.codex/worktrees/team82-windows-ci/ci-evidence/desktop-target'
$env:OCXD024_NATIVE_INPUT = 'C:/Users/Public/ocx-team85-9a452c37d-r1/program/runtime-bundle'
cargo +stable-x86_64-pc-windows-msvc test --manifest-path apps/desktop/tauri/Cargo.toml --locked --offline --target x86_64-pc-windows-msvc --lib team88_pinned_runtime_explicit_port_start_rejects_held_settings_lock -- --ignored --nocapture
```

- [修复前原始日志](explicit-port-before.log) SHA-256 `7435f7b611a782ad69efbe7c884620f23a6a679fcde5c3961da1b0b654dbe99a`。
- [修复后原始日志](explicit-port-after.log) SHA-256 `4b6deca156418446ea589e7146218d9ed96f3611de074c425e3cb67328eb78b2`。
- 复核确认通过夹具 `ocxd024-team88-start-denials-Dt0CMz` 已删除，测试进程 PID 115520 已退出。失败夹具 `ocxd024-team88-start-denials-WSzGjI` 保留。

这条回归直接覆盖 Windows 原生显式端口入口。已保存端口、PID-only、未知监听、访问拒绝及到期的证据见 [r9](../team88-20261129-r9/result.md)。全新已绑定 HOME 的首次 Status 仍沿用 [r6](../team88-20261129-r6/result.md) 的失败结果。共享 `OfficialStatusSource::fetch_inner_at` 仍需传入绑定 Desktop 根、实时 mutation gate 和原 5 秒 deadline，`port::prepare_start` 仍需接收已持有的设置锁。完整 GUI／CLI 同锁、跨宿主异常退出、新候选制品和普通桌面验收待完成。
