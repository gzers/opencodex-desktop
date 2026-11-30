# TEAM88 Windows 受管 HOME 证据定向回执

源码 `9d909f1263f6c78c4bc12e43c5a8440fd4606b9e`，已推送 `feature/024-team86-shared`。合同 `658272d770381300c100a3282b85e2dd27efda9e`。观察账户为本地 `15119`，Medium integrity。验收仍为 `accepted:false`。

待证伪判断是全新绑定 HOME 的登记、固定程序入口、端口设置及监听证据无法在 5 秒内取得，或抽取证据采集后 PID-only、写锁争用和未知监听会被当作空闲。

| 项目 | 状态 | 实测 |
| --- | --- | --- |
| 固定官方 2.99.0 父链、退出 75 与脱离条件 | pass（复用） | Python → Node → Bun。面板 2,296 ms，自动重启 8,344 ms。无监督对照可 detached，禁止 breakaway 的 Job 约束替换。见 [受监督重启回执](b613c71a8-receipt.md)。 |
| 全新绑定 HOME 原生证据 | pass（组件） | 2,440 ms，`Ok((Fresh, true))`，端口设置未创建。夹具准备与解包在计时外。退出 0，1 通过、0 失败。 |
| Status 拒绝写锁、双栈未知监听及已耗尽预算 | pass（定向） | 写锁与 IPv4／IPv6 不明监听返回不可达，耗尽预算返回超时。设置字节和监听元组保持一致，原生运行记录及槽仍为空。退出 0，1 通过、0 失败。 |
| 原生 Start 拒绝 PID-only、跨宿主写锁及未知监听 | pass（定向） | PID-only Start 1.3088 ms，锁争用隐式／显式端口分别 3,002／3,001 ms，未知监听 IPv4／IPv6 为 1／2 ms。拒绝前没有发布新端口设置或启动成功回执，监听断言通过。退出 0，3 通过、0 失败。 |
| 普通桌面生产首次 Status | fail（复用旧基线） | 2,413 ms，`Unreachable / can_start=false`。首拒绝是跨账户同名 Node 的 `OpenProcess` 返回 Win32 5。沿用 `a2a37fe0896c601bdeb798b22b1fa92d3c12ddc6`；本轮未重复该条件。 |
| GUI／PATH ocx 并发、两种原端口状态的回退、中断后未知拒绝、正常启停 | blocked（组合） | 等待入口闭合、持锁回退与权威 HOME 预配。使用 marenben 和全新绑定 HOME，Start／Status／Stop 30／5／10 秒。 |

本轮首错为 MSVC 构建 `E0463: can't find crate for std`，两条命令退出 101，尚未进入断言。显式指定稳定 MSVC `RUSTC`、`RUSTDOC` 后通过。最终两条 Cargo 命令和对同一构建测试可执行文件的三条拒绝回归均有原始日志。固定输入完整包 SHA-256 `14ef6025a9554e9b37ae2bce0c32d6206a4f82ccacb3d07ade20d5e3adaacba7`，内部 npm 摘要 `b920ba0214a046e3c6a73447933ea467d52368d1eefb300e274394247414259c`，manifest 摘要 `42539a22dde96977d7575077d3e27e4537fe2794a46c07c565a73cedb7a11a1a`。旧候选未执行。

生产判定保留固定版本核验、镜像扫描、同锁复验与未知拒绝。沿用 [共享交接](handoff.md) 中的三个接口请求。`terminal_cli.rs::{forward,forwarding_command}` 需闭合可创建入口，`StartPortPlan::commit` 需在持锁期间回退并回读原存在性、字节和 revision，`startup_v2.rs::resolve_with_install` 需接权威 HOME 创建点。证据采集通过仅覆盖组件。

测试夹具已清理。独立持锁宿主退出 77，锁可重新取得，进程和目录已回读。跨会话 Node PID 20144、marenben 和旧失败现场保留。W2、双 SID 和发布暂停。

| 原始日志 | SHA-256 |
| --- | --- |
| [home-evidence-first-build.log](home-evidence-first-build.log) | a9891b432ca48a7caa9552275621f4cd683f78e3fc3700a419f547220860dee3 |
| [home-refusal-first-build.log](home-refusal-first-build.log) | 7b1596b6cdf2aaa228cb63f63f2f481ac39a66860ab8f4a442589e7568e15c74 |
| [home-evidence-final.log](home-evidence-final.log) | 9edfd3eeb48eba0257f64c3bf049d1074fec9da308407fa28065ba5ab1aa5e1d |
| [home-refusal-final.log](home-refusal-final.log) | 0944995e7107bbe5b52036732779917a8956074e30d2a0f206291bff041a579e |
| [home-start-denials.log](home-start-denials.log) | ad0390dc6daffb8135258bec29d29292cd59e65b13c80a878d40ebc0a6f28d7a |
| [home-evidence-cleanup.log](home-evidence-cleanup.log) | 8e9074e89e06010bfe16a49d742c7eda7744d2ab90297b4517019b8f731da1d3 |
