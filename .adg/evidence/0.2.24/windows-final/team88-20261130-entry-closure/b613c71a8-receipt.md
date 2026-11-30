# TEAM88 Windows 受监督重启回执

源码 `b613c71a85c2dde3ead072c27cb39e6399ca3c91`，已推送 `feature/024-team86-shared`。交接 `658272d770381300c100a3282b85e2dd27efda9e`，补充 `a06b5540e5c0b3e863d20d5526afe30b446672d6`。`accepted:false`。

本轮待证伪判断是退出 75 可能在旧 Job 仍存活、仍有监听、运行记录未清空或登记代次已变化时触发替换，或者同一次重启可能登记两次。另核对接线后 PID-only 及跨宿主端口写锁争用仍能在原预算内拒绝。

| 项目 | 结果 |
| --- | --- |
| 固定官方 2.99.0 面板和自动重启 | pass（复用原包）。“Python → Node → Bun”经直接父核验后传播 75，面板／自动重启分别为 2,296／8,344 ms。无监督对照可 detached，禁止 breakaway 的 Job 仍约束替代。首错 `panel request returned None`，选定隔离回环端口后通过。原件 `b72384a9bd5110467932f58cdcd8f9c4ad6c2f8a`、`4a88be2f92ad6c0249cad8fa156192a78b1bb071`。 |
| 产品生命周期定向回归 | pass。14 通过、0 失败、9 忽略，退出 0，最终测试用时 7.38 秒。PID-only Start 605.4 µs 拒绝，隐式／显式端口锁争用分别为 3,002／3,001 ms，拒绝用例通过。 |
| 受监督替换原语 | pass。1 通过、0 失败，退出 0，0.29 秒。覆盖无关 Job、旧 Job 未清空、IPv6 监听、残留 PID／运行端口记录和陈旧代次。旧 Job 清空后只登记一次 `Pending(2)`，测试替代 Job 正常退出并回读 `Closed(2)`。 |
| 普通账户首次 Status | fail（复用基线）。2,413 ms，`Unreachable / can_start=false`。首拒绝为查询跨账户 Node PID 16088 时 `OpenProcess` 返回 Win32 5。证据 `a2a37fe0896c601bdeb798b22b1fa92d3c12ddc6`。保留跨账户 Node 和失败原件。 |
| 普通桌面首次可启动、GUI／PATH `ocx` 同时启动、端口精确回退、各阶段中断后的未知拒绝及正常启停 | blocked（组合验收）。等待入口闭合、持锁回退及权威 HOME 预配。组合试验使用 `marenben` 与全新绑定 HOME，保留 30／5／10 秒。 |

产品首次创建和受监督替换均写入 `Pending`，挂起入 Job，回读登记后 Resume，并核对 Node → Bun 的直接父关系。替换持端口设置锁，核对旧 Job 整树退出、双栈监听清空、官方运行记录及设置 revision。确证未创建时暂留 `Pending`，等待共享回退与回读。

```powershell
cargo +stable-x86_64-pc-windows-msvc test --manifest-path apps/desktop/tauri/Cargo.toml --target x86_64-pc-windows-msvc --locked --offline --lib windows_official_lifecycle024 -- --nocapture --test-threads=1
cargo +stable-x86_64-pc-windows-msvc test --manifest-path test/windows024-native/Cargo.toml --locked --test process restart_exit_requires_complete_original_job_and_clear_listeners -- --exact --nocapture --test-threads=1
```

| 原始日志 | SHA-256 |
| --- | --- |
| `supervised-lifecycle-first.log` | `21450ca90409a4938d4bd45719cf781a91ca2097851448587b37dc90c873a3ca` |
| `supervised-lifecycle-final.log` | `d6cde34e35b6796d8f393c4194118abd924a8cc4f4b46c016c3616cff2f77969` |
| `supervised-restart-primitive.log` | `1ce6c6b1e19385859452c493bc808e61ee1c282b955f8fcde8cc5b97700fbfab` |

本轮没有失败断言。日志记录测试目录移除，持锁宿主退出 77 后可重新取锁。已复核 PID 111408、74108、147276、165340 均未残留。挂起夹具强制退出 242 单独计入清理；正常 Closed 来自替代 Job 的正常退出回读。保留 `marenben`、Profile 和旧失败现场。

共享交接继续沿用 [handoff.md](handoff.md)。截至源码 `b613c71a85c2dde3ead072c27cb39e6399ca3c91`，`StartPortPlan::commit` 尚缺覆盖写后读回失败及确证未创建的同锁精确回退，`terminal_cli.rs::{forward,forwarding_command}` 尚缺白名单和生命周期 IPC 分流，`startup_v2.rs::resolve_with_install` 的权威创建入口尚需集成线确认并接 `Registration::provision_home`。这些前提齐备后再复验真实普通桌面。W2、双 SID 和发布暂停。
