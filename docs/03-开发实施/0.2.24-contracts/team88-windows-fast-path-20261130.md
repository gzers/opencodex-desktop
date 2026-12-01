# TEAM88 Windows 启动归属最短路径

2026-12-01 更新。首次 Status 按当前用户的受管 HOME 验收，Windows 产品入口待验，当前 `accepted:false`。11 月 30 日方案基线为 `feature/024-team86-shared@5891cee8c29e1e1259ecb0a56327d46b30933518`。Windows `ff21b0d0410e8cbbfd4a76dce1cc6ce1a2f58d87` 只改诊断测试。反重力已在 Agent HUD 的 Codex Conversation Integration 回交独立评审 `m-48442dcdc5a7`。补充复核因发送端会话未绑定而未送达。

Windows r20 的普通账户首次 Status 在 2,413 ms 因 `OpenProcess` 访问跨账户 `node.exe` 返回 Win32 5，最终为 `Unreachable`、`can_start=false`。WTS／CIM 探针也未取得可靠归属。r21 已核对锁竞争、PID-only、未知监听和超时拒绝，以及固定包 Start 拒绝时的零新增副作用。保留原进程作对照。Mac 同一基线的隔离启停证据可复用。 [r20](https://github.com/gzers/opencodex-desktop/blob/a2a37fe0896c601bdeb798b22b1fa92d3c12ddc6/.adg/evidence/0.2.24/windows-final/team88-20261129-r20/result.md) · [r21](https://github.com/gzers/opencodex-desktop/blob/a2a37fe0896c601bdeb798b22b1fa92d3c12ddc6/.adg/evidence/0.2.24/windows-final/team88-20261130-r21/result.md) · [Mac 回执](../../../.adg/evidence/0.2.24/windows-final/team88-shared-20261129/macos-lifecycle-evidence.md)

## 建议范围

1. 关窗口后由托盘里的 Desktop 继续持有运行归属，终端启停通过当前用户的 `ocxd` IPC 转交同一生命周期。显式退出 Desktop 后的独立终端启停建议延后。明确退出提示与正常关停行为后再变更产品，区分关闭窗口、主动退出与崩溃。
2. 宿主异常退出时，以仍可核实的事实提供只读诊断，缺少原始进程树退出证明时显示归属未知并禁止新的 Start。崩溃自动接管建议延后。若必须支持独立终端宿主或自动接管，先在普通用户启动环境验证跨会话宿主生存、原进程和 Job 句柄的延续及认证接续。 [Windows 嵌套 Job](https://learn.microsoft.com/en-us/windows/win32/procthread/nested-jobs)
3. 建议把同一账户手工指定 Desktop 私有 HOME 后直接运行私有脚本、Node 或外部官方 CLI 定义为受管模式之外的操作。观察到与本 HOME 相关且归属不明的记录或监听时仍拒绝。手工调用如果尚无可观察证据，不能承诺全能检测。任何由产品正常入口触发的旁路仍须闭合。

## 入口与持锁合同

| 入口 | 需证明的行为 |
| --- | --- |
| Desktop GUI、托盘、原生菜单、`ocxd` 生命周期 IPC | 所有创建及 Restart 的替换段进入同一 HOME 锁。核对普通 runner 兜底与重启语义。 |
| PATH `ocx` | 以固定 2.99.0 的实际命令及参数白名单保留只读参数、标准流与退出码。生命周期转交受管宿主。可创建的 `ensure/gui`、Codex shim、官方服务、`update`、会触发替换的 `sync/link` 等逐项接入、证明不可达或显式拒绝，覆盖别名及可变选项。 |
| 包内入口与外部 CLI | 固定内部探测、启动、诊断的调用者和参数。产品不得经裸脚本绕开锁；同账户手工旁路适用待确认的范围。核对计划任务及 SCM 服务是否仍能激活同一 HOME。 |
| 官方面板 `POST /api/system/restart` 与内部自动重启 | 优先验证固定原包的监督路径及 detached spawn 条件。逐个证实受管入口没有创建登记外的进程，或能在创建前可靠限制。 |

固定 OpenCodex 2.99.0 已有监督重启协议。Windows 用原包验证了面板和自动重启两条路径：Node 和 Bun 均返回退出码 `75`，未观察到替代监听。Desktop 复用该协议，产品入口仍须证明每次替换都经过同一 HOME 锁和登记，并在替换前核实原进程树已退出。若有受支持入口能绕过登记，应在解决该入口后再判定 HOME 空闲。[上游 sidecar](https://github.com/lidge-jun/opencodex/blob/v2.99.0/desktop/src-tauri/src/sidecar.rs) · [上游 supervisor](https://github.com/lidge-jun/opencodex/blob/v2.99.0/desktop/src-tauri/src/supervisor.rs) · [Windows 原包与原生回执](https://github.com/gzers/opencodex-desktop/blob/0045b65379d9eedc1d26c3a09d216f65b05b3a6c/.adg/evidence/0.2.24/windows-final/team88-shared-20261129/windows-receive.md)

- 启动方在同一 `PortSettingsGuard` 下复验绑定和运行事实，先持久登记代次，再写端口和创建进程。复用已有挂起创建时入 Job 与 Resume 前核验。当前 `StartPortPlan::commit` 替换文件后仍需读回，故读回、截止时间和创建边界都在回退覆盖内。确证未创建才在同锁下恢复端口文件的存在性、原字节和 revision，回读确认后才撤销本次未决登记。无法复验、创建结果未定或回退超时时保留未决登记并拒绝。
- 首次 Status 核实当前用户的私有 HOME 绑定、安装状态、HOME 锁和本 HOME 的运行记录。首次空闲以创建该目录时写入且可核验的 `Fresh` 为据。曾启动过的 HOME 只有在正常停止并核验 `Closed` 后才能恢复空闲。已有目录缺登记、未完成启动、仅有 PID、锁竞争或归属无法确认时，5 秒内显示「运行状态未知」并禁用启动。
- GUI、PATH `ocx`、托盘和官方重启等所有受支持的创建或替换入口共用本 HOME 的锁和登记后，首次 Status 可据此判定 `ManagedHomeIdle`，省去全机同名进程扫描。其他账户运行的 Node 或对该进程的访问被拒绝，均不单独阻止启动。用户点击 Start 时仍在锁内复核。
- 端口按模式处理。自动模式若经实际入口验证会在 Start 时由系统分配可用端口，首次 Status 可省去端口扫描。固定模式在 Start 时核对服务所需的监听地址和端口，以实际绑定、就绪和归属为准。仅承诺 IPv4 回环时，IPv6 同号监听本身不构成冲突。发现与本 HOME 有关但归属不明的监听时，仍显示未知并禁启。
- 正常 Stop 须有整树退出、正常根退出码、双栈监听清空及运行记录缺席的闭合证据，才允许发布 `Closed`。仅凭持久 PID 或锁释放不能收养实例或恢复空闲。已观察到宿主中断的未决代次保留未知，强制夹具清理单独记账。

## 分工与验证顺序

Mac 和 Windows 继续在 `feature/024-team86-shared` 按下表并行。Mac 核对固定原包与现有接线，列明可直接复用的行为，只补受支持入口的缺口，再通过 Git 回交接口和源码 SHA。Windows 已在定向用例中用 2,440 ms 将已绑定空 HOME 判为 `Fresh`，该日志缺完整源码 SHA。普通账户的产品入口仍以 r20 的失败为最近实测结果，收到共享接口后验证下列场景。[Windows 回执](https://github.com/gzers/opencodex-desktop/blob/0045b65379d9eedc1d26c3a09d216f65b05b3a6c/.adg/evidence/0.2.24/windows-final/team88-shared-20261129/windows-receive.md)

| 写者 | 文件和交付 |
| --- | --- |
| Mac | `apps/desktop/tauri/src/modules/runtime/terminal_cli.rs`、`terminal_cli_windows.rs`、`terminal_cli_path.rs`、`port.rs` 及独立共享 CLI／端口测试。Mac 同时独占必要的内部 IPC 接线，写集增加 `apps/desktop/tauri/src/modules/ipc/{mod,service,endpoint}.rs`。Mac 同时独占 `apps/desktop/tauri/src/lib.rs` 的内部 IPC 监听挂载与拒绝后继续监听。Mac 独占 `apps/desktop/tauri/src/commands/terminal_cli.rs::input` 的绑定锚点选择，确保沙箱与启动时使用同一目录。HOME 预配仍由独立交接确定。交固定参数分发和持锁回退接口，Windows 消费其准确 SHA。 |
| Windows | `apps/desktop/tauri/src/infrastructure/windows_official_lifecycle024.rs`、`windows_official_lifecycle024_tests.rs`、`windows_official_runtime024/**`、`test/windows024-native/**`。负责原生归属、持久登记、现有 Job、退出 `75` 闭合以及普通令牌实测。 |

若必须修改表外入口或共用测试文件，先经 Git 指明路径和唯一写者。运行包完整制品 SHA-256 为 `14ef6025a9554e9b37ae2bce0c32d6206a4f82ccacb3d07ade20d5e3adaacba7`。其中 2.99.0 npm 归档 SHA-256 为 `b920ba0214a046e3c6a73447933ea467d52368d1eefb300e274394247414259c`。回执分别记录两个对象与实际执行源码。

1. 复用固定原包的面板与自动重启、入 Job 和中断拒绝证据。在 Desktop 产品入口核对剩余缺口，优先验证 GUI、PATH `ocx` 和重启替换是否共用本 HOME 的启动保护。
2. 用同一源码 SHA 构建 Desktop，由 Windows 普通账户验证首次 Status。保留其他账户的 Node，新建且有可信登记的 HOME 应在 5 秒内允许启动（`can_start=true`）。本 HOME 留有未完成启动记录时，应在 5 秒内显示「运行状态未知」并禁启（`can_start=false`）。再从真实 GUI 与 PATH `ocx` 并发启动同一空闲 HOME，核对至多创建一个实例。已确认的只读命令透传，范围外命令在创建前拒绝。
3. 使用端口文件缺席和已有 revision 两种初态，验证创建前失败后文件存在性、原字节和 revision 精确回退。覆盖登记后未创建、挂起入 Job、Resume 后就绪前及就绪后中断，后继保持未知拒绝。验证正常 Start／Status／Stop 分别满足 30／5／10 秒和完整退出断言。
4. 同轮定向断言通过后才汇合双平台 CI 并固定一个同源候选。受控 HTTPS 下载是独立门禁，保留确认前零原生 GET、确认后校验固定摘要与同一 attemptId 终态的证据要求。候选冻结前不跑 W2 或双 SID。失败记录首错、耗时、源码、包摘要和准确清理结果。本轮不改官方包、日常配置或账户策略，不发布。
