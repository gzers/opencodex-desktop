# TEAM88 Windows 启动归属最短路径

2026-11-30。状态为建议待确认，当前 `accepted:false`。代码基线为 `feature/024-team86-shared@5891cee8c29e1e1259ecb0a56327d46b30933518`。Windows `ff21b0d0410e8cbbfd4a76dce1cc6ce1a2f58d87` 只改诊断测试。反重力已在 Agent HUD 的 Codex Conversation Integration 回交独立评审 `m-48442dcdc5a7`。补充复核因发送端会话未绑定而未送达。

Windows r20 的普通账户首次 Status 在 2,413 ms 因 `OpenProcess` 访问跨账户 `node.exe` 返回 Win32 5，最终为 `Unreachable`、`can_start=false`。WTS／CIM 探针也未取得可靠归属。r21 已核对锁竞争、PID-only、未知监听和超时拒绝，以及固定包 Start 拒绝时的零新增副作用。保留原进程作对照。Mac 同一基线的隔离启停证据可复用。 [r20](https://github.com/gzers/opencodex-desktop/blob/a2a37fe0896c601bdeb798b22b1fa92d3c12ddc6/.adg/evidence/0.2.24/windows-final/team88-20261129-r20/result.md) · [r21](https://github.com/gzers/opencodex-desktop/blob/a2a37fe0896c601bdeb798b22b1fa92d3c12ddc6/.adg/evidence/0.2.24/windows-final/team88-20261130-r21/result.md) · [Mac 回执](../../../.adg/evidence/0.2.24/windows-final/team88-shared-20261129/macos-lifecycle-evidence.md)

## 建议范围

1. 关窗口后由托盘里的 Desktop 继续持有运行归属，终端启停通过当前用户的 `ocxd` IPC 转交同一生命周期。显式退出 Desktop 后的独立终端启停建议延后。明确退出提示与正常关停行为后再变更产品，区分关闭窗口、主动退出与崩溃。
2. 宿主异常退出时，以仍可核实的事实提供只读诊断，缺少原始进程树退出证明时显示归属未知并禁止新的 Start。崩溃自动接管建议延后。若必须支持独立终端宿主或自动接管，先在普通用户启动环境验证跨会话宿主生存、原进程和 Job 句柄的延续及认证接续。 [Windows 嵌套 Job](https://learn.microsoft.com/en-us/windows/win32/procthread/nested-jobs)
3. 建议把同一账户手工指定 Desktop 私有 HOME 后直接运行私有脚本、Node 或外部官方 CLI 定义为受管模式之外的操作。观察到可疑记录或监听时仍拒绝。手工调用如果尚无可观察证据，不能承诺全能检测。任何由产品正常入口触发的旁路仍须闭合。

## 入口与持锁合同

| 入口 | 需证明的行为 |
| --- | --- |
| Desktop GUI、托盘、原生菜单、`ocxd` 生命周期 IPC | 所有创建及 Restart 的替换段进入同一 HOME 锁。核对普通 runner 兜底与重启语义。 |
| PATH `ocx` | 以固定 2.99.0 的实际命令及参数白名单保留只读参数、标准流与退出码。生命周期转交受管宿主。可创建的 `ensure/gui`、Codex shim、官方服务、`update`、会触发替换的 `sync/link` 等逐项接入、证明不可达或显式拒绝，覆盖别名及可变选项。 |
| 包内入口与外部 CLI | 固定内部探测、启动、诊断的调用者和参数。产品不得经裸脚本绕开锁；同账户手工旁路适用待确认的范围。核对计划任务及 SCM 服务是否仍能激活同一 HOME。 |
| 官方面板 `POST /api/system/restart` 与内部自动重启 | 优先验证固定原包的监督路径及 detached spawn 条件。逐个证实受管入口没有创建登记外的进程，或能在创建前可靠限制。 |

上游 2.99.0 已有监督协议。其 Desktop sidecar 注入 `OCX_DESKTOP_SUPERVISED=1`，运行端核对启动时的直接父进程，监督方以退出码 `75` 识别重启请求。Windows 固定包先验证 Node → Bun 的实际父链和退出码传播，覆盖父宿主存活、消失及自动重启入口。确认可用后，再接入本项目的 HOME 锁、登记和 Job，保留替换前的整树退出核验。仅设置环境变量或观察到 `75` 都不足以证明接线成功。若可走 detached spawn 且无法可靠限制，应记录唯一旁路并暂停候选，单独裁定入口范围或实现方案。 [上游 sidecar](https://github.com/lidge-jun/opencodex/blob/v2.99.0/desktop/src-tauri/src/sidecar.rs) · [上游 supervisor](https://github.com/lidge-jun/opencodex/blob/v2.99.0/desktop/src-tauri/src/supervisor.rs)

- 启动方在同一 `PortSettingsGuard` 下复验绑定和运行事实，先持久登记代次，再写端口和创建进程。复用已有挂起创建时入 Job 与 Resume 前核验。当前 `StartPortPlan::commit` 替换文件后仍需读回，故读回、截止时间和创建边界都在回退覆盖内。确证未创建才在同锁下恢复端口文件的存在性、原字节和 revision，回读确认后才撤销本次未决登记。无法复验、创建结果未定或回退超时时保留未决登记并拒绝。
- Status 在原 5 秒内核对当前 SID、私有数据根／HOME／程序根的对象身份，确认安装门与 HOME 锁，并验证可信首次登记状态或已核验的 `Closed`。首次需有可区别于既有历史丢失的初始化或登记证据。核对官方 PID／端口运行记录、外部监督、相关 IPv4／IPv6 监听，最后复核身份、登记与端口 revision。只有在受支持创建入口闭合后，这组正面证据才可替代全机同名镜像扫描并投影为 `ManagedHomeIdle`。PID-only、锁竞争、绑定或登记异常、未知监听和超时仍拒绝。
- 正常 Stop 须有整树退出、正常根退出码、双栈监听清空及运行记录缺席的闭合证据，才允许发布 `Closed`。仅凭持久 PID 或锁释放不能收养实例或恢复空闲。已观察到宿主中断的未决代次保留未知，强制夹具清理单独记账。

## 分工与验证顺序

代码仍在同一 `feature/024-team86-shared` 分支，以明确文件单写并行。现阶段可先做固定包命令矩阵及零安装器的只读／隔离验证设计。范围确认且重启旁路可闭合后，再落实行为改动。

| 写者 | 文件和交付 |
| --- | --- |
| Mac | `apps/desktop/tauri/src/modules/runtime/terminal_cli.rs`、`terminal_cli_windows.rs`、`terminal_cli_path.rs`、`port.rs` 及独立共享 CLI／端口测试。Mac 同时独占必要的内部 IPC 接线，写集增加 `apps/desktop/tauri/src/modules/ipc/{mod,service,endpoint}.rs`。Mac 同时独占 `apps/desktop/tauri/src/lib.rs` 的内部 IPC 监听挂载与拒绝后继续监听。HOME 预配仍由独立交接确定。交固定参数分发和持锁回退接口，Windows 消费其准确 SHA。 |
| Windows | `apps/desktop/tauri/src/infrastructure/windows_official_lifecycle024.rs`、`windows_official_lifecycle024_tests.rs`、`windows_official_runtime024/**`、`test/windows024-native/**`。负责原生归属、持久登记、现有 Job、退出 `75` 闭合以及普通令牌实测。 |

若必须修改表外入口或共用测试文件，先经 Git 指明路径和唯一写者。运行包完整制品 SHA-256 为 `14ef6025a9554e9b37ae2bce0c32d6206a4f82ccacb3d07ade20d5e3adaacba7`。其中 2.99.0 npm 归档 SHA-256 为 `b920ba0214a046e3c6a73447933ea467d52368d1eefb300e274394247414259c`。回执分别记录两个对象与实际执行源码。

1. 用固定原包证伪面板和自动重启可绕过归属登记的假设。先拿实际父链、退出码、创建与监听轨迹，再决定接线。遇到未闭合产品旁路则先收口该入口。
2. 复用已有原子入 Job 和拒绝证据，在同一 MSVC 编译产物上验证普通用户全新 HOME 首次 Status 在 5 秒内 `can_start=true`，跨账户不可读 Node 保持原状。然后验证 GUI 与 CLI 并发至多创建一次、明确只读命令保持透传、范围外命令在创建前拒绝。实际 PATH 可执行入口可从同 SHA 构建直接执行。
3. 使用端口文件缺席和已有 revision 两种初态，验证创建前失败后文件存在性、原字节和 revision 精确回退。覆盖登记后未创建、挂起入 Job、Resume 后就绪前及就绪后中断，后继保持未知拒绝。验证正常 Start／Status／Stop 分别满足 30／5／10 秒和完整退出断言。
4. 同轮定向断言通过后才汇合双平台 CI 并固定一个同源候选。受控 HTTPS 下载是独立门禁，保留确认前零原生 GET、确认后校验固定摘要与同一 attemptId 终态的证据要求。候选冻结前不跑 W2 或双 SID。失败记录首错、耗时、源码、包摘要和准确清理结果。本轮不改官方包、日常配置或账户策略，不发布。
