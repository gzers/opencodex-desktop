# TEAM88 共享接口交付与 Windows 接续

状态：共享接口已交付，Windows 生产验证待完成，`accepted:false`。

源码分支 `feature/024-team86-shared`，交付 SHA `0d6f5ac29a47b72bd0df8d762385834f5544677e`，包含 Windows 已推送的原生基线 `f8bcc79ee812324581c5d6c6cf0d8bc58a82ff9d`。承接 [TEAM88 请求](../team88-20261128-r1/shared-interface-handoff.md)。macOS 已通过 Rust 格式检查、16 项端口与 Status 定向用例、严格 Clippy 和 Git 差异检查。Windows 的生产 Start 接线及实机组合验证由 Windows 继续。 同一源码 SHA 的持续集成见 [Actions 46236913613](https://github.com/gzers/opencodex-desktop/actions/runs/46236913613)。

## 共享接口与接线顺序

1. GUI 与生产 CLI IPC 使用同一 `OfficialStatusSource`。Windows 官方 2.99 Status 传入已绑定的 Desktop data root、可重复检查的安装变更门和原 5 秒截止时间。根未绑定、门缺失、变更进行中或门取锁失败时均拒绝空闲推断。保留现有 owner 判定和 `ManagedHomeIdle` 投影。
2. 保存端口以及保存／显式两条 Start 入口统一使用 `PortSettingsGuard::lock_for_start(data, home, deadline)` 协调同一目标。普通保存通过同一设置锁。原生 Start 拿锁后复核记录、运行包、进程、监听和上下文，锁等待取原 Start 截止与 3 秒锁上限中的较早者。持锁期间使用 `read()`，避免再调用内部会取同一锁的 `prepare_start`。
3. 保存端口路径先检查原已保存端口上的未知监听，再调用 `guard.plan_start()`。计划只保留候选回环侦听 socket，不改设置。可通过 `plan.port()` 获取候选端口，原生复核须能区分本次保留 socket 和外部监听。复核通过后调用 `plan.commit()`，重读修订，需要改动才原子写入并回读。提交释放 socket 以便子进程绑定，设置锁仍由调用方持有。显式端口路径使用同一设置锁，保留只读行为。
4. 调用方持锁跨过挂起进程创建，直到有另一宿主可读且能核验的正向启动事实，或能够证明本次创建的进程树已退出。覆盖创建后到事实可见前的取消、错误及宿主异常退出。OS 自动释放文件锁只证明锁已释放，子进程和监听需独立确认。创建后若无法收敛到正向事实或完整退出，后继保持未知拒绝。Start／Status／Stop 预算仍为 30／5／10 秒。

## 无法读取的 node.exe

[2dbea8902](../team88-20261129-r11/result.md) 中，普通用户对 PID 20144 单独或组合请求 `PROCESS_QUERY_LIMITED_INFORMATION` 与 `SYNCHRONIZE` 均收到 Win32 错误 5。空 HOME 的 Status 在 3,188 ms 返回 `Unreachable`。PID、文件名、会话、目录中没有记录和拒绝访问均无法排除关联。PID 20144 保持未知，不能据此开放 Start。参考 [Microsoft 进程访问权限](https://learn.microsoft.com/en-us/windows/win32/procthread/process-security-and-access-rights)。

可采纳的排除依据为稳定的 OS 进程身份，加上可独立核验的已加载可执行文件身份，并证明该文件不属于此 HOME 所有获准启动入口可能使用的受管镜像集合。匹配依赖受保护的文件身份和完整的入口约束；单独的路径字符串或对当前磁盘文件重新取哈希无法证明正在运行的镜像身份。不同账户只有在核验进程实际令牌，并证明 HOME、运行包对象权限和继承或委派句柄均切断关联时，才可作为排除依据。当前权限探针没有取得这些证据。参考 [OpenProcessToken](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-openprocesstoken)。

若普通环境持续读不到无关进程，优先评估用受保护的每 HOME 启动记录和 Windows Job Object 证明本 HOME 的进程树。Windows 支持创建时加入 Job，Chromium 也以 Job 约束子进程。采用前须证明 GUI、CLI 及任何仍可写同一 HOME 的外部或遗留入口均被覆盖，记录不可串用，宿主中断后可证明 Job 成员和后代退出，并独立核验端口监听。只要任一覆盖缺失，继续当前扫描与未知拒绝。本交付只冻结判定条件，不将外部实现视为本项目实测通过。参考 [Windows Job Objects](https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects)、[进程创建属性与 Job 列表](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute)、[Chromium Windows Sandbox](https://github.com/chromium/chromium/blob/main/docs/design/sandbox.md)。

## Windows 启动入口与宿主接续

本次入口复核基于 `feature/024-team86-shared@1fb1a9180e517a1f2868cf8f550d67a3f8adc68b`，共享 Status 和端口持锁接口已于 `0d6f5ac29a47b72bd0df8d762385834f5544677e` 交付。本机用于核对官方入口的 2.99 归档 SHA-256 为 `b920ba0214a046e3c6a73447933ea467d52368d1eefb300e274394247414259c`。Windows 验证以各轮实际包摘要为准。

| 入口 | 当前行为及待补证明 |
| --- | --- |
| Desktop GUI、托盘、原生菜单、`ocxd` 生命周期 IPC | 经过共享生命周期分发。已核定的 Windows 托管官方 2.99 身份进入原生 owner 路径。Start 和 Restart 的创建段均须登记。普通 runner 兜底需单独核对。 |
| Windows PATH `ocx.exe` | 透传参数并注入同一 HOME 及 `OCX_NO_DESKTOP_HANDOFF=1`。能启动或替换进程的命令须转入原生登记，或在创建前拒绝。只读查询按实际调用核验。 |
| 私有 `ocx-runtime.cmd` 和指定同一 HOME 的外部官方 CLI | 私有入口透传参数并继承调用方 HOME。固定 `--version` 探测有独立调用事实。官网 CLI 的 `start`、可创建的 `ensure`、调用 ensure 的 Codex shim、无活实例时的 `gui` 和 `restart` 均应核对。只收口 PATH 不足以排除可直接调用脚本且使用同一 HOME 的路径。 |
| 官方服务、托盘、更新 | 核对服务安装、修复、启停与重启、计划任务／WinSW、托盘及其内部重启和运行包更换。每个可激活入口须登记，或取得其不可达的独立证明。 |
| 官方控制台 `POST /api/system/restart` | 可以重启代理。官方会在真实监督下以退出 75 请求重启，也有 detached spawn 路径。Desktop 尚未接入此退出语义。核对替代进程是否经过同一登记。环境标记本身不能证明监督。 |

Windows r17 代码 `37d1cb2ff9cb4a5496d15dd1eaf4012f2490b3e9`、证据 `docs/024-windows-boundary@219d60b493297f65a63b9d07c7628ee9a2f33773`，证明挂起进程在 OS 创建时已加入 Job，保留受限标准句柄继承。该轮 MSVC 运行包含两份未提交的接线，只能按证据范围接收。普通账户首次 Status 仍复用 r16 的 `Unreachable`。 [r17 回执](https://github.com/gzers/opencodex-desktop/blob/219d60b493297f65a63b9d07c7628ee9a2f33773/.adg/evidence/0.2.24/windows-final/team88-20261129-r17/result.md)

在获准创建前登记 SID、Desktop 数据根、HOME、固定运行包、端口和代次，覆盖创建前、挂起入 Job、Resume、就绪、取消和失败。当前 `OWNERS` 仅驻宿主内存，服务 Job 无 kill-on-close。后继宿主复用 `OwnerContinuity`，向仍持有原始进程与 Job 句柄的创建 broker 核验受保护 SID pipe、OS PID／FILETIME、限时新挑战及当前绑定上下文。broker 在普通用户会话中是否独立存活须实测。只观察锁释放、缺记录、根 PID、退出码或 `DETACHED_PROCESS` 均不能确认原实例归属或整树退出。缺少可信接续和退出证明时保持未知。

首次空闲使用 `ManagedHomeIdle`。在同一截止时间核验当前 SID、数据根、HOME、固定运行包、可重复检查的安装门、槽、设置锁、启动记录、外部监督及 IPv4／IPv6 监听。只有全部创建和替换入口都受登记约束，且其它能使用同一 HOME 的路径已被独立排除，才能以空记录和原生检查替代全机扫描。任一证据不可读、监听未知、争锁或超时均保持拒绝。不可读 `node.exe` 继续适用前节的独立排除条件。

Windows 侧负责原生 Job、broker、生命周期接线及对应定向回归。共享 CLI 分发、安装入口或 Status 接口如需调整，先在 Git 回传具体路径、合同和基线，约定一方写入、另一方复验。已有 Status 上下文和端口持锁接口可直接复用。

## 最新源码复核

- Mac Doctor 修复已推送至 `feature/024-team86-shared@1fb1a9180e517a1f2868cf8f550d67a3f8adc68b`。进程组退出检查在原 2 秒清理窗口内复查短暂的 `EPERM`，并以 `ESRCH` 确认退出。Doctor 子进程等待仍为 5 秒。本机通过严格 Clippy、9 项 Doctor 用例及后端全量回归。对应 SHA 的 macOS 后端 Actions 已通过。保留 [原失败 CI](https://github.com/gzers/opencodex-desktop/actions/runs/46236913613) 和 [macOS 修复 CI](https://github.com/gzers/opencodex-desktop/actions/runs/46243947734/job/141286747441)。
- Windows 源码 `codex/024-windows-team86-native@3ff89af70d184cbddfe7d8766bdb5b3b58f6a2ca` 已将保存端口与显式端口纳入同一设置锁，并在创建前复核端口和修订。净差检查通过，与 Mac 修复的 Git 合并预检无冲突。前者目前在 Start 返回时释放设置锁，取消与超时分支的原始句柄仍仅由当前宿主内存中的 `Owner` 保留。接续时须覆盖挂起创建之后的取消、失败、超时和宿主中断，证明后继能核验有效登记或整树退出。r17 原语证据继续沿用，后继需回交匹配源码的生产测试证据，结论维持 `accepted:false`。

## 定向验证合同

- 复用 [74ba3dd5d](../team88-20261129-r7/result.md) 的独立宿主挂起和异常退出证据，以及 [5d03dda62](../team88-20261129-r15/result.md) 的固定包拒绝、监听、超时、争锁和清理证据。保留原始目录与摘要，旧候选无需重跑。
- 新接线在普通用户隔离夹具和固定官方 2.99 字节上验证生产采集器。可信空 HOME 首次 Status 应在 5 秒内得到 `can_start=true`。PID-only、访问拒绝、锁竞争、变更门无法读取、未知监听或超时均保持拒绝，且无新增进程、监听或端口设置写入。PID 20144 所在环境仍读不到镜像时，分别记录真实冷启动受阻及可证明空闲的对照，不互相替代。
- 单独验证 GUI 与 CLI 两宿主争用：覆盖保存端口、显式端口及正常和异常创建路径，同一 HOME 至多一次到达创建边界。第二宿主只能在持锁期间等待或拒绝，或在锁释放后读到有效启动事实／退出证明。核对设置修订、进程身份、真实监听和夹具清理。强制清理仅记为夹具操作。
- 对 GUI／托盘／IPC、PATH CLI、运行包入口及官方代理重启，分别证明进入同一登记边界或在创建前被拒绝。能指定同一 HOME 的外部路径须另举排除证据。复用 r17 原生入 Job 证据。
- 用两个独立宿主验证登记后创建前、入 Job 后 Resume 前、Resume 后就绪前和就绪后中断。后继须重新认证存活 broker、确认整树退出，或保持未知拒绝。覆盖过期／丢失记录、PID 重用、不同根／HOME／SID／包、broker 缺席及未知监听。强制夹具清理单独记录。
- 证据随 Windows 后继源码 SHA 回交，注明 Windows、MSVC、账户令牌、官方包摘要和测试树状态。双平台 CI 及 Windows 生产接线完成后再固定新候选。当前 `accepted:false`，暂不进入 W2、双 SID 或发布。

## macOS 停止后立即查询

源码已推送至 `feature/024-team86-shared@5891cee8c29e1e1259ecb0a56327d46b30933518`，基线 `5313c83a3c1e7a31312c377d41f0295cc11a6a80`。基线的 Stop 已完成，但紧接着的 Status 在 0 ms 返回缓存的 `Running`。托管官方运行包现会即时重新采集状态，避免一秒防抖掩盖正常状态切换。Windows 原已使用即时采集。Start／Status／Stop 仍按 30／5／10 秒判定。

| macOS arm64 官方 2.99.0 隔离实测 | 用时 | 结果 |
| --- | ---: | --- |
| 全新 HOME 首次 Status | 120 ms | 实时 `Stopped`，`can_start=true`，无 PID 或端口 |
| Start | 2,654 ms | 启动成功，实际子进程使用 Desktop 私有 `CODEX_HOME` |
| 运行中 Status | 250 ms | 实时 `Running`，健康正常，版本 2.99.0，有 PID 和端口 |
| Stop | 776 ms | 正常停止，返回可启动 |
| 停止后立即 Status | 118 ms | 实时 `Stopped`，`can_start=true`，无 PID 或端口 |

实测使用生产状态采集器。产品进程在隔离 HOME 和安装根运行，外网和真实用户配置读取探针均被系统沙盒拒绝。最终一轮仅将用于核对受控子进程环境的只读 `/bin/ps` 放在沙盒外，前一轮该观测步骤因沙盒无法执行。确认无残留进程，已清理夹具，真实 `~/.codex` 的 inode、权限和 mtime 前后一致。完整日志与原始失败保存在 macOS，精简取证见 [本机回执](macos-lifecycle-evidence.md)。

同一 SHA 的 macOS 本机工作区回归通过。工作区输出共 2,433 项通过、0 项失败、52 项忽略，另在隔离 HOME 下独立通过 1 项 metadata 进程树测试。工作区测试使用绝对 Node 26.8.1 入口，限制外网及真实配置访问，保留本地 socket 和回环，测试夹具已清理。独立 metadata 用例运行在沙盒外，以便系统 `/bin/ps` 验证进程树。前置失败、隔离边界和日志摘要见 [本机回执](macos-lifecycle-evidence.md)。

截至 21:05（上海时间），同一 SHA 的前端、发布工具、Windows smoke 证据已通过，macOS 与 Windows 后端 CI 正在跑。 [Actions 46264124172](https://github.com/gzers/opencodex-desktop/actions/runs/46264124172)

普通账户的生产首次 Status 仍在无法核验另一账户的 `node.exe` 时安全返回未知。已保存端口回退和用户确认后的生产下载 GET 仍待 Windows 回交。 [Windows 最新回执](https://github.com/gzers/opencodex-desktop/blob/25d77822c271cba5d29523638ad12d8b4cc5654b/.adg/evidence/0.2.24/windows-final/team88-shared-20261129/windows-receive.md)

两端生产验证及对应 CI 通过后，才合入同一 main SHA 并构建候选。macOS 签名 DMG 和 GUI 实机验收留给固定候选。本轮 `accepted:false`，W2、双 SID 和公开发布继续暂停。

## 2026-11-30 后继路径

基于 Windows 回执 a2a37fe08 和反重力评审，已记录[启动归属最短路径与定向验证](../../../../../docs/03-开发实施/0.2.24-contracts/team88-windows-fast-path-20261130.md)。范围待确认。先核对固定官方包的面板和自动重启，后续以受支持入口闭合、同锁登记和原生空闲证据为准。当前 accepted:false。

## 2026-12-01 普通账户接续

共享分支已交付 ec71fa48074b62bc91f2407a92eebe7bb9fbfd20，含首次登记、同锁端口回退、终端转发及启动绑定修复。请按[定向任务与证据](../team88-shared-20261201-cli-binding/result.md)回交真实普通账户结果。

## 2026-12-02 普通账户正式切根入口

接收 Windows 请求 d30ac143f 与实机证据 833dc82a1。共享源码为 feature/024-team86-shared@d6413dad2aecd6c7c8506a0e6cb0e4493ecf223e。设置页现在可直接调用受保护的 reference_only 切换。显式确认允许初始化所选专用空目录，已有新版根沿用其中的配置。OpenCodex HOME 的首次登记仍由正常启动路径负责。

1. Windows 从上述 SHA 构建 Desktop，使用已有私密快照的专用普通账户正常启动，保留其他账户的 Node 和旧 Pending 夹具。记录原用户配置根、实际 HOME 与 PATH；先确认当前服务空闲、终端 PATH 登记已撤销且无保护操作占用。
2. 打开「设置 → 安装配置 → 用户数据与配置 → 完整查看与复制路径 → 切换用户配置根」。选择该账户专用的空目录 U，确认切换；完全退出 Desktop 并重启。在完整路径中核对 U、U/desktop、U/opencodex/home，再从设置登记该账户的正式终端入口。在新终端用 where.exe ocx 和 ocx --version 核对实际解析结果。
3. 单列首次冷开 Status 与环境就绪后 Status。前次冷开 1.4 ms 返回 canStart=false，首错仍保留；已就绪 Fresh 3290.5 ms，Pending 3915.5／3068 ms。只有可信空闲且允许启动后才从 GUI 与 PATH ocx 并发 Start，采集到达创建边界的次数（至多一次）、服务 PID、实际端口以及正常 Start／Status／Stop 的 30／5／10 秒结果。未知时记录首错并保留现场。
4. 正常 Stop 后撤销测试 PATH 登记，从相同入口选择原用户配置根，确认、退出并重启。用原私密快照核对绑定、HOME、用户 PATH、配置与残留，记录测试目录处置。若任一保护检查拒绝，回交具体步骤与错误，不提权、不手写绑定。

Mac 定向验证通过：cargo test --lib commands::data_root::tests 14 项；settings-data-root-migration 与 settings-paths-v2 两套界面测试共 32 项；前端类型检查和 cargo clippy --lib -- -D warnings 通过。覆盖取消选目录、确认前零写、确认后单次切换请求、非空无效目录拒绝、重启切入及切回。Windows 真实并发、正常启停和还原待回交。accepted:false。

## 2026-12-02 切换操作持锁时核验当前 HOME

共享源码 feature/024-team86-shared@7e2d2cd35b47d60c64224d0314954a1d514cd9fd。Windows 在 d6413dad2 上通过了空闲检查、互斥及仅有 PID 时拒启的三项组件测试。实机未保存新根，当次点击缺少后端阶段日志，程序身份能否解析仍待实机区分。[Windows 原始回执](https://github.com/gzers/opencodex-desktop/blob/7b73bc5745c612006b221beab2e44b1f87e69c46/.adg/evidence/0.2.24/windows-final/team88-d641-normal-20261202/binding-refusal/handoff.md)

GUI 和 IPC 的切换操作现在持原写租约调用 `runtime_for_binding`，在原 5 秒内重新采集当前 HOME 状态。只有同一操作可排除自身占用，程序身份、启动登记、端口与锁仍按原条件检查。结果仅用于本次切换，普通 Status 和 Start 权限单独采集。

Mac 最终源码上的 Rust 定向回归 83 项通过，包括其他租约拒绝、身份缺失拒绝、实际 IPC 保存与重启读回及操作冲突；严格 Clippy 通过。Windows MSVC 目标的测试代码经 cargo xwin check --target x86_64-pc-windows-msvc --tests 检查通过，新 Windows 原生用例待实跑。

1. Windows 取上述源码，在已准备固定官方 2.99 的专用普通账户设置 OCXD024_NATIVE_INPUT。进入 apps/desktop/tauri，执行 `cargo test --lib team88_binding_lease_checks_fresh_and_pending_without_enabling_start -- --ignored --nocapture --test-threads=1`。核对 Fresh 与 Pending 两种结果。保留其他账户的 Node 和原失败证据。
2. 从同一源码构建真实 Desktop。沿上节设置入口选专用空目录 U，确认保存、完全退出并重启，采集实际根 U、U/desktop、U/opencodex/home。拒绝分支核对保存指针仍为原值；若再次失败，分开记录程序身份解析、Status 的耗时及首次拒绝阶段、目标路径与绑定保存结果，日志排除凭据。
3. 只有可信空闲才接续已约定的 GUI／PATH 并发与正常启停，Start／Status／Stop 预算为 30／5／10 秒。按上节还原绑定与 PATH，留存结果并清理专用夹具。当前 accepted:false，W2／双 SID 与发布继续暂停。

## main 安装包与普通账户验收

PR #73 已合入共享分支，main 已从 9a452c37d 快进至 b8ad470aebd155e6cf4c44f940ecd3b84ad52699。本次双平台 CI 与候选安装器均使用该提交。此前开发版的切根和重启结果见 [Windows 回执](https://github.com/gzers/opencodex-desktop/blob/fbdc1cdf368514e947ca8e3cec556dd3bb625f9f/.adg/evidence/0.2.24/windows-final/team88-settings-4f03-20261202/result.md)。[main CI](https://github.com/gzers/opencodex-desktop/actions/runs/46909873474) · [候选打包](https://github.com/gzers/opencodex-desktop/actions/runs/46909941207)

候选打包已通过。下表记录本地解包后复算的 SHA-256。Windows 两个安装器及 macOS 更新包均已使用该源码提交内的更新公钥通过 Minisign 验签。

| Windows 安装器 | 字节数 | SHA-256 |
| --- | ---: | --- |
| MSI（x64，en-US） | 300548096 | `b1efe15bbcb5c3dd080fe73f6b4e36c43f83cdca63f48a8066cffe4a9d82627b` |
| NSIS（x64） | 299594574 | `b58652deab4c4e3e2f953066a380c01d731bb9b00138da428fa201d871ff0811` |

Windows 构建机报告 MSI 和 NSIS 的 Authenticode 均为 NotSigned，本地复核也未发现嵌入签名。macOS 应用的 ad hoc 签名验证通过，DMG 未签名，应用与 DMG 均无装订的公证票据。[Windows 候选包下载](https://github.com/gzers/opencodex-desktop/actions/runs/46909941207/artifacts/15623311594) · [Windows 核验记录](windows-candidate-b8ad470ae.json) · [macOS 核验记录](macos-candidate-b8ad470ae.json)

同一 main SHA 的双平台 CI 已通过，可以开始以下实机验收。首轮 Windows 后端通过了回归、最终 EXE 与普通账户冒烟，前端、发布工具及 Windows 冒烟证据检查也已通过。首轮 macOS 后端因未分配到托管 runner 被取消；定向补跑后，macOS 后端回归与主线 arm64 构建均通过，GitHub 记录本次 CI 的六个作业全部成功。[首轮 Windows 后端](https://github.com/gzers/opencodex-desktop/actions/runs/46909873474/job/143562065509) · [主线 CI 最终结果](https://github.com/gzers/opencodex-desktop/actions/runs/46909873474/attempts/2)

Windows 使用 marenben 的普通桌面会话，保留其他账户现有的 Node 进程。通过设置页把根切到本账户专用空目录 U，完全退出并重启，读回 U、U/desktop 和 U/opencodex/home。分别记录环境就绪后首次 Status 的耗时及 canStart：可信空闲应在 5 秒内允许启动，未完成登记应在 5 秒内显示未知且禁启。仅在可信空闲时通过 GUI 与已核对的 PATH ocx 并发启动，采集实际创建次数、PID、端口与正常 Start／Status／Stop 的 30／5／10 秒结果。还原原绑定和 PATH，核对残留，保留实机结果或首错。当前 accepted:false，待普通账户安装版回执。
