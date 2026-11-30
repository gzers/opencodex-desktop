# TEAM88 Windows 原生 HOME 登记回执

2026-11-30，`accepted:false`。合同 `658272d770381300c100a3282b85e2dd27efda9e`，IPC 写集补充 `510c5bc4f11295126a2a313bcfbfa6885ef80024`，源码 `feature/024-team86-shared@ecaeca7323832851ee42b72f9790dc551f89b9ab`。原始日志按字节归档，摘要见同目录 `SHA256SUMS`。

待证伪判断：登记能在权威创建边界区分新 HOME 与既有历史缺失，且中断、绑定变化或过期不会使未决代次成为可启动状态。

| 项目 | 状态 | 结果 |
| --- | --- | --- |
| 固定官方 2.99.0 重启 | pass / blocked | 复用 `b72384a9bd5110467932f58cdcd8f9c4ad6c2f8a`。受监督面板和自动重启自然退出 75，原 Job 和监听清空。未监督 detached 替代仍在原 Job。直接父退出后已无可触发重启的监听，分项保留 blocked。 |
| Windows MSVC 原生定向回归 | pass | 17 通过，退出 0，命令 3,547 ms。覆盖已有 HOME 拒绝初始化、过期无副作用、未决跨打开及错代次、错绑定和中断字节。测试 EXE SHA-256 `05cf0e089cd237cb899bd77d3b66ba32243d134ebf28b6e8a5931811e44ba35a`。 |
| 产品生命周期定向回归 | pass | 13 通过、9 忽略，退出 0，测试 6.05 s。已跑 PID-only、锁竞争、监听与预算拒绝。依赖固定包或普通桌面等前提的忽略项未计通过。 |
| 普通用户首次 Status | blocked | 复用 `a2a37fe0896c601bdeb798b22b1fa92d3c12ddc6`，2,413 ms 返回 `Unreachable / can_start=false`，首拒绝 `process.rs::require_images_idle → OpenProcess(node.exe,16088)`，Win32 5。登记尚未接入生产。跨账户 Node 保留。 |
| 真实 GUI／PATH ocx 并发、端口回退、中断拒绝、正常启停 | blocked | 待 HOME 创建接线、持锁回退和终端创建入口闭合。后继须保留原未决状态，正常启停仍按 Start／Status／Stop 30／5／10 秒。 |
| 候选 MSI／NSIS 与下载门禁 | pending | 当前提交为定向原生代码。同源候选制品及其摘要须在双平台 CI 和联验后回交。 |

首错为独立 harness 的 `E0433`，Job 回归引用了产品 crate 模块和 `tempfile`。修正后首个测试断言在 `windows_cli024.rs:701`，子测试过滤路径与独立 harness 的 crate 根不符，两个 writer 回执均缺席。两次失败均保留原日志，修正后复验全通过。

测试结束后核对本轮 Profile 夹具目录数为 0。PATH 夹具使用的私有键已删除并回读缺席，Job 夹具进程 68600 正常退出，原 Job 查空。保留 marenben 及 Profile、跨账户 Node、先前失败现场。会话状态回读为 marenben session 3 已断开。本轮未运行 W2、双 SID 或发布。

## 共享层接续请求

- 请为 `modules/data_root/startup_v2.rs::resolve_with_install` 指定唯一写者。`modules/data_root/bootstrap.rs::resolve_default_startup` 已有经校验的安装根。`data_root::initialize/create_partitions` 创建 Desktop 根、六个 Desktop 分区及元数据，内部 HOME 则由 `resolve_with_install` 在 `check(&home)` 后创建。若仍由递归建目录先创建最后一级，原生层无法区别证明首次创建与既有登记丢失。对首次内部 HOME 建立调用原生适配，传入私有数据根 pin、安装根 pin、经检查的 HOME 和同一操作截止时间。原生 `Registration::provision_home` 须独占创建最后一级（父目录由权威创建方准备），绑定目录身份，建立并验证 Fresh。已有 HOME、外部 HOME、无有效安装绑定、缺失或无效登记保持拒绝。`bootstrap::resolve_locked_with_boundary` 仅检查 HOME，未承担首次创建。
- 请回交 `modules/runtime/port.rs::StartPortPlan::commit` 的持锁回退接口和测试 SHA。覆盖替换后读回失败、创建前预算耗尽，恢复并回读端口文件存在性、原字节与 revision。确证未创建且回退验证通过才从 Pending 转为 RolledBack。
- 请回交 `terminal_cli.rs::{forward,forwarding_command}` 与生命周期 IPC 的固定参数接线 SHA、可达命令范围和测试。可创建或替换的入口须共用 GUI 的 HOME 锁或创建前拒绝。Windows 消费共享提交后才能以登记和目标端口替换全机同名镜像扫描。
