# TEAM88 Windows Start 拒绝路径回归

accepted:false

实测源码 `94f67696a5c31b24e2949adc59c01dc85d2dc766`。待证伪判断为在 PID-only、端口写锁已持有、进程镜像不可查询、未知监听或预算耗尽时，生产 Start 会拒绝且无端口和启动副作用。固定官方 2.99 运行包 manifest SHA-256 为 `42539a22dde96977d7575077d3e27e4537fe2794a46c07c565a73cedb7a11a1a`。

| 场景 | 状态 | 实测 |
| --- | --- | --- |
| 全新已绑定 HOME | fail（复用 r6） | 非提升令牌下 3,179 ms 返回 `Err(Unreachable)`，`can_start=false`。首个失败断言 `bound empty HOME did not prove idle: Err(Unreachable)`。底层首错为 `OpenProcess(node.exe, 20144)` 返回 Win32 5。 |
| PID-only | pass | Start 2 ms 返回 `windows024_owner_unknown`。无设置、锁文件、子进程、监听及启动日志。 |
| 端口写锁竞争 | pass | Start 3,001 ms 返回 `TargetLockTimeout { timeout_ms: 3000 }`。原夹具锁文件保持，端口设置、子进程、监听及启动日志均未生成。Status 拒绝读取被锁配置。 |
| 镜像访问拒绝 | pass | Start 3,467 ms 返回 `windows024_owner_unknown`。无端口设置、锁文件、子进程、监听及启动日志。修复覆盖 r8 首错 `image-query-denied: Start wrote port settings`。本轮夹具和环境进程的镜像查询均出现 Win32 5。 |
| 未知双栈监听 | pass | IPv4 4 ms、IPv6 1 ms，Start 均返回 `windows024_unowned_listener`。端口设置原字节和监听不变，无锁文件、启动日志或 HOME 记录。Status 同样拒绝。 |
| 越过 deadline | pass | Start 到期返回 `Timeout`，测试自窗口建立起 250 ms。到期 Status 同样拒绝。Start 未进入端口设置和启动日志准备，HOME 为空、无 Owner 槽。窗口原预算为 Start 30 秒、Status 5 秒、Stop 10 秒。 |
| 清理 | pass | 两个固定运行包用例的目录和本轮监听及超时夹具均已移除。原 Job 强制清理挂起夹具 PID 117532，子进程退出 242，活动成员 0，独立 PID 查询确认已不存在。环境 PID 20144 仍存在。r8 失败夹具 `ocxd024-team88-start-denials-hvz3xc` 连同失败设置留存。强制清理不计正常 Stop 或 Closed。 |

```powershell
. test/windows024-native/msvc-env.ps1 -RustRoot 'D:/Users/15119/WorkSpace/Code/tools/opencodex-desktop/.toolchain' -Tools 'D:/Users/15119/WorkSpace/Code/tools/opencodex-desktop/.toolchain/msvc-w1c/msvc'
$env:CARGO_TARGET_DIR = 'C:/Users/15119/.codex/worktrees/team82-windows-ci/ci-evidence/desktop-target'
$env:OCXD024_NATIVE_INPUT = 'C:/Users/Public/ocx-team85-9a452c37d-r1/program/runtime-bundle'
cargo +stable-x86_64-pc-windows-msvc test --manifest-path apps/desktop/tauri/Cargo.toml --locked --offline --target x86_64-pc-windows-msvc --lib team88_pinned_runtime_start -- --ignored --nocapture
cargo +stable-x86_64-pc-windows-msvc test --manifest-path apps/desktop/tauri/Cargo.toml --locked --offline --target x86_64-pc-windows-msvc --lib -- --nocapture team88_bound_home_rejects_locked_port_and_unowned_ipv4_and_ipv6_listeners team88_start_refuses_unowned_listeners_before_port_preparation team88_expired_start_refuses_before_port_preparation
```

两次 Cargo 退出码均为 0，分别通过 2 和 3 条测试。

- [固定运行包原始日志](team88-start-native-denials.log) SHA-256 `949b79629711ec9487ccbd442be60838a162f40ac22c904a86dde3e422ca1fca`。
- [双栈监听与超时原始日志](team88-synthetic-denials.log) SHA-256 `673a754b154a9319b8059ada89e2d89ccb369e68a4ffdd56b5ba252c5745e3f6`。
- [空 HOME 原始证据](../team88-20261129-r6/result.md)、[双宿主原语证据](../team88-20261129-r7/result.md)、[修复前失败证据](../team88-20261129-r8/result.md)。

本次修复使原生 Status 和 Start 复用程序镜像判定，并把进程身份检查移到端口设置写入前。生产 Status 的绑定 Desktop 根和实时 mutation gate 仍需由 `OfficialStatusSource::fetch_inner_at` 传入。`port::prepare_start` 仍需支持调用方持有的同一设置锁，锁覆盖复验、选端口、写入、创建进程和跨宿主可读的启动事实，详见[现有交接](../team88-20261128-r1/shared-interface-handoff.md)。本次 Start 在读取现有设置锁后释放它，完整的同锁复验、两个生产宿主并发和宿主异常退出仍待联调。同一源码 SHA 的双平台 CI、新 MSI／NSIS 及普通桌面验收均待完成。
