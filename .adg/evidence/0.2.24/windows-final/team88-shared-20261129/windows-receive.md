# TEAM88 Windows 接收回执

`accepted:false`。本回执复用 r16／r17 实测，未启动旧候选。待证伪判断仍为：已绑定的新 HOME 在 5 秒内可证明空闲，两个宿主持同一端口设置锁时同一启动窗口最多创建一次，证据不明时拒绝且无启动副作用。

Windows 源码 `codex/024-windows-team86-native@3ff89af70d184cbddfe7d8766bdb5b3b58f6a2ca` 已推送，含创建时加入 Job 的 `37d1cb2ff9cb4a5496d15dd1eaf4012f2490b3e9`。共享 `0d6f5ac29a47b72bd0df8d762385834f5544677e` 的 Status 上下文和 `PortSettingsGuard` 已接入。两个生命周期文件的 blob 与 r17 实测一致，分别为 `e7ea1c9623227ab6e5300bfedbbfedc38165c0cd` 和 `124ba32c5f51efcba961c129887de598dfc0d729`。保存和显式端口的原生启动均持同一把锁，覆盖空闲复验、创建、Resume 和首次正向观测。

| 项目 | 状态 | 证据 |
| --- | --- | --- |
| 已绑定的新 HOME 首次 Status | fail | r16 在 3,007 ms 返回 `Err(Unreachable)`，Cargo 退出 101。首断言 `bound empty HOME did not prove idle: Err(Unreachable)`。`process.rs::require_images_idle` 查询 session 1 的 `node.exe` PID 20144 得 Win32 5，拆分查询及同步权限也拒绝。该轮实际令牌为 15119 Medium RDP，marenben 正式验收待做。 |
| PID-only、争锁、未知双栈监听及预算耗尽 | pass（定向） | r16 验证拒绝。r17 独立宿主持锁时 Start 在 3,001 ms 拒绝，锁宿主退出 77 后可重新取锁。原生夹具未写目标端口或进入启动。完整安装制品路径待验收。 |
| 创建时入 Job 与清理 | pass（原语） | r17 MSVC 退出 0，8 通过、5 跳过。挂起时已属 Job，Resume 后退出 0、令牌 SID 一致、Job 清空。r16／r17 记录的进程及夹具目录已复核清理，失败证据保留。 |
| 生产 GUI／CLI 并发及宿主中断 | blocked | 原生端口锁接线已交付。PATH 入口及跨宿主持久登记和可信接续仍缺。 |
| 同一 main SHA 双平台 CI、MSI／NSIS、marenben 新 HOME 验收 | blocked | 本次 fetch 的 main 仍为作废 `9a452c37d3005119042d81ee1ae8f62c4920c4d0`。[Actions 46243947734](https://github.com/gzers/opencodex-desktop/actions/runs/46243947734) 属于 `feature/024-team86-shared@1fb1a9180e517a1f2868cf8f550d67a3f8adc68b`，不含 Windows 后继，不能用作新候选门禁。 |

## 共享线最小交付

1. 在共享 `apps/desktop/tauri/src/modules/runtime/terminal_cli.rs` 的 `forward`／`forwarding_command` 审定 Windows PATH `ocx.exe` 分发。当前它将同一 HOME、`OCX_NO_DESKTOP_HANDOFF=1` 和原参数交给官方 Node，并调用 `process.status()`。可创建或替换后台实例的命令必须转入同一生命周期边界，或在创建前拒绝。只读查询继续保留原转发约定。验收需单独记录 PATH `ocx.exe` 与 `ocxd` 生命周期 IPC 的实际入口。
2. 定义每 HOME 的持久启动登记及缺席能成立的覆盖范围。创建前在原端口设置锁下登记 SID、绑定根和 HOME、固定运行包、端口与代次。后继只接受可认证的原 broker／Job 活性或完整树退出证明。约定登记读写接口、回执格式及替换入口覆盖；Windows 负责 native Job／broker 和正常退出核验。未知继续拒绝。
3. 对可直接指定同一 HOME 的运行包和官方脚本、服务／计划任务、托盘和官方重启，逐项证明已进入相同边界、在创建前拒绝，或由于现有边界而不可达。登记缺席、锁释放、PID、会话和路径字符串不能独立排除不可查询进程。IPv4／IPv6 监听仍须在 Start 和 Status 的原截止内独立核验。

共享交付后先验证正常与异常时两个宿主只有一个到达创建，覆盖登记后创建前、挂起入 Job、Resume 后及就绪后中断。两个入口在未知时均核对端口设置 revision、新进程、监听及回执无变化。新候选沿用 Start／Status／Stop 30／5／10 秒。确认空闲才启动，强制夹具清理另记，W2、双 SID 和发布暂停。

原始证据：[r16](https://github.com/gzers/opencodex-desktop/tree/169c8b97bad6e6bb9e70565878f0baa1ad000d7c/.adg/evidence/0.2.24/windows-final/team88-20261129-r16)、[r17](https://github.com/gzers/opencodex-desktop/tree/219d60b493297f65a63b9d07c7628ee9a2f33773/.adg/evidence/0.2.24/windows-final/team88-20261129-r17)。关联共享合同见 [handoff.md](handoff.md)。

## r19 Windows 后继

源码 `codex/024-windows-team86-native@2fa74179216d4adae617b518572fd15cd60ce361` 已推送，可由共享线接入。在同一独立宿主持锁期间，保存端口走 command wrapper，显式端口走原生执行入口，两次都在 3 秒锁上限附近拒绝。[r19 原始证据与清理](../team88-20261129-r19/result.md)。生产首次空闲以及两宿主创建的依赖仍为本回执列出的入口覆盖、每 HOME 持久登记及宿主接续；`accepted:false`

## 保存端口后、创建前的预算边界

静态核对 `2fa7417921` 发现保存端口的 Start 路径在同一把锁中依次执行 `port_plan.commit()`、`window.remaining()?` 和 `OwnedRuntime::create_suspended`。共享提交在原子替换设置文件前检查截止时间，替换后还要读回设置。若新 revision 已写入但读回期间耗尽预算，随后会在创建前返回超时，设置可能已经变化。现有 r19 与过期预算回归覆盖的是进入此阶段之前的拒绝。这个时间窗尚未在产品实测触发。[调用顺序](https://github.com/gzers/opencodex-desktop/blob/2fa74179216d4adae617b518572fd15cd60ce361/apps/desktop/tauri/src/infrastructure/windows_official_lifecycle024.rs#L510-L518) · [共享端口提交](https://github.com/gzers/opencodex-desktop/blob/2fa74179216d4adae617b518572fd15cd60ce361/apps/desktop/tauri/src/modules/runtime/port.rs#L204-L254)

请共享线在每 HOME 启动登记合同中一并定义该阶段失败的设置语义，提供同一 guard 内可核验的撤回或等价提交接口。Windows 收到合同后用原截止时间覆盖原设置缺席和已有 revision 两种情况，在端口提交后、创建前注入截止；核对设置恢复到原状态，确认未创建进程、无监听、无启动回执，并验证后继宿主不会把未完成的登记当作正向证据。Start 截止时间维持 30 秒。

## 合并候选与 CI 回读

2026-11-29 17:44（Asia/Shanghai）通过仓库代理核对远端。`feature/024-team86-shared` 与 `codex/024-windows-team86-native` 同为 `5313c83a3c1e7a31312c377d41f0295cc11a6a80`，包含 Windows `2fa74179216d4adae617b518572fd15cd60ce361` 和 macOS Doctor `1fb1a9180e517a1f2868cf8f550d67a3f8adc68b`。`git diff --check` 和 MSVC 工具链下的 `cargo fmt --all -- --check` 已通过。

[合并分支 Actions 46248527845](https://github.com/gzers/opencodex-desktop/actions/runs/46248527845) 对应上述 SHA。回读时 `windows-smoke-evidence`、`release-tools` 和 `frontend` 已通过，`backend-windows` 与 `backend` 仍运行中。`main` 仍为已作废的 `9a452c37d3005119042d81ee1ae8f62c4920c4d0`，新 main 候选与 MSI／NSIS 摘要待交付。TEAM90 的治理头为 `ab7eebad5c644889ac179aab8dae9526ed68b93e`，共享交接头为 `13e3c1dda580d538015c0ede7b9a6aeb00e34851`。开放接口、首次 Status 首错及 r19 清理证据见上。`accepted:false`。

## CI 终态与缺包供应交接

[Actions 46248527845](https://github.com/gzers/opencodex-desktop/actions/runs/46248527845) 对应特性分支 `5313c83a3c1e7a31312c377d41f0295cc11a6a80`。`backend`、`backend-windows`（含普通令牌最终 EXE smoke）、`frontend`、`release-tools` 和 `windows-smoke-evidence` 均成功，`build` 跳过。该次 run 的 Windows EXE 制品为 `15307811931`，无 MSI／NSIS。重新 fetch 后 `origin/main` 仍是作废的 `9a452c37d3005119042d81ee1ae8f62c4920c4d0`。新 main 的同源 CI 与安装器门禁待满足。

缺包确认下载独立受阻。`bundle_download.rs::release_url` 使用 `https://github.com/gzers/opencodex-desktop/releases/download/v0.2.24/runtime-bundle-0.2.24-win32-x64.tar.gz`。TEAM88 经指定仓库代理发出 HEAD，返回 HTTP 404。HEAD 只记录当时供应地址不可用，不能计入原生 GET 证据。旧 Actions 归档仅作为已校验夹具使用。

请共享线交付候选可用的受控 HTTPS 供应及生产原生 GET 观测入口。验收需按同一 attemptId 关联确认、首个 GET、传输和终态，确认前 GET 为零。沿用 TLS、重定向策略及候选内嵌归档 SHA-256 校验。保持当前发布状态。本轮缺包实际下载、首次 Status 修复及生产 GUI／CLI 并发仍未通过。`marenben` 的 RDP session 3 为 Active。本次回读未启动候选或服务，无新增测试残留。`accepted:false`。

## 保留不可读进程的复验条件

2026-11-29 19:52（Asia/Shanghai）经仓库代理 fetch，Windows 与共享特性头仍为 `5313c83a3c1e7a31312c377d41f0295cc11a6a80`，治理头仍为 `ab7eebad5c644889ac179aab8dae9526ed68b93e`。只读检查确认 `marenben` 的 RDP session 3 为 Active，原 `node.exe` PID 20144 仍在 Administrator 控制台 session 1。本次复核了现场和源码，r16 首错的实测令牌仍是 15119 Medium RDP。

[Status 与 Start 共用的空闲判定](https://github.com/gzers/opencodex-desktop/blob/5313c83a3c1e7a31312c377d41f0295cc11a6a80/apps/desktop/tauri/src/infrastructure/windows_official_lifecycle024.rs#L854-L898) 已检查 HOME 绑定、记录、端口和固定程序镜像。Windows 在 [镜像身份检查](https://github.com/gzers/opencodex-desktop/blob/5313c83a3c1e7a31312c377d41f0295cc11a6a80/apps/desktop/tauri/src/infrastructure/windows_official_runtime024/process.rs#L275-L295) 打开同名进程时遇 Win32 5，缺少可核验的排除依据。[PATH ocx 转发](https://github.com/gzers/opencodex-desktop/blob/5313c83a3c1e7a31312c377d41f0295cc11a6a80/apps/desktop/tauri/src/modules/runtime/terminal_cli.rs#L916-L971) 仍能在 Windows 生命周期锁以外把同一 HOME 交给官方 Node。r19 的双入口争锁证据只覆盖原生 command wrapper 和原生显式端口入口。

请共享线收口所有能为同一 HOME 创建或替换实例的入口，并规定持久登记在什么条件下足以证明该 HOME 从未启动或已正常退出。需从真实终端验证 PATH `ocx` 经过同一启动边界。若仍有允许的创建入口在边界之外，须能独立核验其归属。仅凭会话号、进程名或空端口继续拒绝。接口到位后，保留 PID 20144，在 `marenben` 的普通令牌和全新已绑定 HOME 上先跑 `team88_bound_empty_home_status_can_start_within_five_seconds`，记录耗时、退出码和首错。通过后才跑真实 GUI 与 PATH `ocx` 同时 Start，并核对最多一次创建。沿用 30／5／10 秒预算。当前 `accepted:false`。本次无产品启动和新增测试残留。

## 停止后实时 Status 后继接收

Windows 实现分支已快进并推送至 `5891cee8c29e1e1259ecb0a56327d46b30933518`，文档依据为 `docs/024-team88-shared@b58769f4483934b5549be773998da55f542c1616`。本次源码差异将托管运行包停止后立即查询的行为推广到 macOS，Windows 已使用实时查询。Windows 原生生命周期、镜像核验、PATH 分发及端口设置接口在两个 SHA 间无差异。

MSVC x64 执行 `cargo +stable-x86_64-pc-windows-msvc test --manifest-path apps/desktop/tauri/Cargo.toml --locked --offline --target x86_64-pc-windows-msvc --lib modules::status::tests::`，退出 0，16 通过、0 失败、0 忽略。包含 `stopped_proxy_does_not_keep_stale_running_state`、`source_admission_failure_is_unknown_and_bypasses_cached_success` 和 `source_timeout_is_a_frozen_contract_value`。`git diff --check 5313c83a3..5891cee8c` 通过。此次只验证 Status 模块，生产实机仍沿用 r16 的 3,007 ms `Err(Unreachable)` 及 Win32 5 首错。

`marenben` 的 RDP session 3 为 Active，PID 20144 仍在 Administrator console session 1。现场和生产证据前提无变化，本次没有运行产品或创建实机夹具，无新增实机残留。首次可信空闲、生产 GUI／PATH `ocx` 并发、端口回退及缺包下载仍依赖本回执前述交付。`main` 仍为作废候选。当前 `accepted:false`。

## 5891cee8c CI 终态

2026-11-29 21:43（Asia/Shanghai）回读 [Actions 46264124172](https://github.com/gzers/opencodex-desktop/actions/runs/46264124172)，对应 Windows 与共享特性分支共同源码 `5891cee8c29e1e1259ecb0a56327d46b30933518`。`backend`、`backend-windows`、`frontend`、`release-tools`、`windows-smoke-evidence` 均成功，`build` 跳过。Windows job `141350143965` 的普通账户最终 EXE smoke 通过。该步骤由 `test/smoke/windows-ordinary-startup.ps1` 执行，覆盖 runner 的临时普通账户启动。真实 `marenben` 会话保留不可读 PID 20144 的首次 Status 仍待验证。

| Actions 归档 | ID | 归档 SHA-256 |
| --- | --- | --- |
| `windows-msvc-candidate` | 15312824053 | `ecda2b570c6944d72281eb68a3af191a65fe504e9586466bd22f76f98aa3e774` |
| `windows-startup-evidence` | 15313850070 | `26d50755f18ef70c07255549393a4aa113d22f71b2ba18b54b883ca311c00a33` |

表中摘要来自 Actions 的归档元数据。`main` 仍为作废的 `9a452c37d3005119042d81ee1ae8f62c4920c4d0`，等待新主线候选及 MSI／NSIS 实测摘要。源差异核对确认 Windows 原生生命周期、镜像检查、PATH 分发及端口持锁接口自 `5313c83a3` 无变化。已有回执中的每 HOME 归属及共享入口、端口回退和缺包供应依赖仍待交付。首错继续引用 [r16](../team88-20261129-r16/result.md) 的 Win32 5、3,007 ms、Cargo 101。

只读复核 `marenben` RDP session 3 为 Active，`node.exe` PID 20144 仍在 Administrator console session 1。本次复核未运行产品、未创建夹具，无新增清理项。`accepted:false`。

## PATH 入口审定与普通桌面首次 Status

以共同特性头 `5891cee8c29e1e1259ecb0a56327d46b30933518` 复核。PATH `ocx.exe` 的 `bin/ocx.rs::invocation` 仅将原参数交给相邻的 `ocxd.exe --ocxd-runtime-cli`。`bin/ocxd.rs` 在初始化前调用 `terminal_cli::dispatch`，随后在 `terminal_cli.rs::forward` 取当前用户绑定，`forwarding_command` 将原参数、选定 Node 与脚本、同一个 `OPENCODEX_HOME` 和 `OCX_NO_DESKTOP_HANDOFF=1` 交给子进程。`forward` 直接调用 `process.status()`。这条转发链不取得 GUI Start 使用的 `PortSettingsGuard`。审定证明了入口差异。具体哪些官方参数能创建、替换或重启实例仍需按固定 2.99.0 逐项核对。[PATH 分发](https://github.com/gzers/opencodex-desktop/blob/5891cee8c29e1e1259ecb0a56327d46b30933518/apps/desktop/tauri/src/modules/runtime/terminal_cli.rs#L874-L972) · [GUI 原生入口](https://github.com/gzers/opencodex-desktop/blob/5891cee8c29e1e1259ecb0a56327d46b30933518/apps/desktop/tauri/src/commands/windows_lifecycle024.rs#L1-L38)

请共享集成线负责 `modules/runtime/terminal_cli.rs::forward` 和 `forwarding_command` 的 Windows 分发，明确固定运行包各类受支持命令的创建能力。允许创建或替换的路径须在独立宿主和 GUI 间复用同一 HOME 的持锁准入与创建，无法证明为只读的转发须在创建前拒绝。保留已支持的只读转发参数、标准流与退出码。Windows 负责检查原生进程创建和后继行为。另一个 `commands/discovery.rs::probe` 调用限定 `--version`，使用隔离 HOME、清空继承环境及独立 Query Job，不计为同 HOME 的 Start 证据。[版本探测](https://github.com/gzers/opencodex-desktop/blob/5891cee8c29e1e1259ecb0a56327d46b30933518/apps/desktop/tauri/src/commands/discovery.rs#L407-L479)

后续定向验证要以实际 GUI 请求和 PATH `ocx.exe` 交叉启动，核对同一 HOME 最多一次创建。分别在首宿主挂起创建后和 Resume 后中断，后继必须识别已认证的存活实例或安全拒绝，不能用退出宿主、空端口或不可读进程推导空闲。Windows 在持久归属接口到位后记录 port revision、新进程、监听和回执。启动前失败的端口回退按本回执既有交付项执行。

本次 MSVC 编译退出 0，通过 `--list` 确认已有 `team88_bound_empty_home_status_can_start_within_five_seconds`。测试程序 SHA-256 `ec682620015a4c69d9a5d610e876cce5393c69b5e611ddcaccf98e3d98ecc652`。复用的固定运行包归档 SHA-256 `14ef6025a9554e9b37ae2bce0c32d6206a4f82ccacb3d07ade20d5e3adaacba7`，清单 SHA-256 `42539a22dde96977d7575077d3e27e4537fe2794a46c07c565a73cedb7a11a1a`。旧候选只提供固定夹具字节，未启动旧产品 EXE。普通桌面测试待执行，仍保留 session 1 的 `node.exe` PID 20144，本次没有执行 Status 或 Start。该轮若首次 Status 返回未知，即保留原日志并结束这组试验。

## 普通账户首次 Status 实测

marenben Medium、RDP session 3 的一次性实测已完成。共同特性源码 5891cee8c 上，全新绑定 HOME 首次 Status 在 2,413 ms 返回 Err(Unreachable)，can_start=false。首错为 process.rs::require_images_idle 打开 session 2 的 node.exe PID 16088 得 Win32 5。原 session 1 对照 PID 20144 仍在。测试未进入 Start，夹具及测试进程已清理。数值退出码未采集，Rust harness 原日志为 1 failed。详见 [r20 原始证据](../team88-20261129-r20/result.md)。

请将此前入口覆盖与持久登记交接用于本次已确认的普通令牌场景。PATH ocx 的 forward／forwarding_command 仍待共享线收口，Windows 在可信归属接口到位后复验首次空闲、持锁创建和宿主接续。main 仍为作废候选，本轮 accepted:false。

## r21 定向回归与待接入共享接口

Windows 定向回归已推送至 `codex/024-windows-team86-native@ff21b0d0410e8cbbfd4a76dce1cc6ce1a2f58d87`。本轮只改 Windows 测试文件。MSVC 13 项通过，固定包 Start 拒绝另有 1 项通过。普通账户首次 Status 仍复用 r20 的 2,413 ms、Err(Unreachable)、OpenProcess(node.exe, 16088) Win32 5。对照 Node 保留。详见 [r21 原始证据](../team88-20261130-r21/result.md)。

共享交付按 `feature/024-team86-shared@5891cee8c29e1e1259ecb0a56327d46b30933518` 核对。请共享集成线回传含以下接口的源码 SHA：

1. `modules/runtime/terminal_cli.rs::forward`／`forwarding_command` 对可创建或替换实例的 Windows PATH 请求复用原生准入与 `PortSettingsGuard`，无法核对创建能力时在创建前拒绝。只读透传维持原参数、标准流和退出码。核对固定运行包、服务和重启等其它能进入同一 HOME 的入口。
2. 规定每 HOME 持久登记的写入、读回和缺席语义，覆盖创建前、挂起、Resume 后和宿主崩溃。Windows 端现有 `OWNERS` 仅驻内存，需要用留存 Job／broker 或可信整树退出证据核验同一 SID、已绑定 HOME、包身份和代次。锁与记录能覆盖所有创建入口后，即用本 HOME 的证据及 IPv4／IPv6 目标监听代替全机同名镜像扫描。归属不明继续拒绝。
3. `modules/runtime/port.rs::StartPortPlan::commit` 提供同一 guard 下可验证的设置及 revision 回退，或等价事务，覆盖设置写入后到首次成功创建之间的失败。

Windows 收到源码后复测 marenben 全新绑定 HOME 的 5 秒首次 Status，再验证真实 GUI／PATH ocx 双宿主、首宿主中断接续、同锁回退和 30／5／10 秒正常启停。main 及同源安装器仍待交付，当前 `accepted:false`。

## 固定 2.99.0 命令路径核对与单用户验收门禁

本轮待证伪判断是：全新绑定 HOME 的空闲证明能排除已确认与本 HOME 无关的 Node，同时在不能确认本 HOME 归属或端口状态时拒绝。Start 从复验到创建持同一端口设置锁。拒绝时，端口设置、进程、监听及启动回执无变化。

固定官方 2.99.0 归档 SHA-256 为 `14ef6025a9554e9b37ae2bce0c32d6206a4f82ccacb3d07ade20d5e3adaacba7`。对归档执行静态核对，未执行以下命令：

| 路径 | 可创建或替换实例的分支 |
| --- | --- |
| `src/cli/dispatch.ts:99–108`、`src/cli/index.ts:569,922–941` | `start` 进入 `handleStart`／`startServer`，随后启动托盘服务或分离子进程。 |
| `src/cli/index.ts:959–984,995–1008` | 重启、更新替换及恢复后的启动。 |
| `src/service/cli.ts:280,319–331,366–391` | 服务修复、安装或启动。 |
| `src/cli/sync-command.ts:84–90`、`src/cli/link-apply-restart.ts:51–64` | 满足条件时，同步或链接应用触发替换。 |

共享修复应覆盖表中能够触达同一受管 HOME 的分支。只拦 `start` 仍会留下其它创建路径。Windows 的 PATH `ocx` 在 `terminal_cli.rs::forward`／`forwarding_command` 保留原参数与 HOME，并设置 `OCX_NO_DESKTOP_HANDOFF=1`，仍可在 GUI 的 `PortSettingsGuard` 之外进入上述官方路径。请共享线交付创建路由、每 HOME 持久登记和 `StartPortPlan::commit` 的失败回退。Windows 在登记缺席可信后以 SID、绑定 HOME、运行记录和双栈目标端口为判定范围，保留本 HOME 归属不明时的拒绝。会话号、同名镜像或 Win32 5 单独都不足以确定进程归属。

| 单用户验收项 | 状态 | 证据／待满足条件 |
| --- | --- | --- |
| 当前 Windows 源码 | 已推送 | `ff21b0d0410e8cbbfd4a76dce1cc6ce1a2f58d87`，含 r21 定向回归。 |
| 首次 Status 证明空闲 | fail | [r20](../team88-20261129-r20/result.md) 普通账户 `marenben`，2,413 ms，`Err(Unreachable)`，`can_start=false`。首错 `process.rs::require_images_idle → OpenProcess(node.exe, 16088)`，Win32 5。首断言为 `bound empty HOME did not prove idle: Err(Unreachable)`。 |
| 拒绝及无启动副作用 | pass（定向） | [r21](../team88-20261130-r21/result.md) MSVC 退出 0，13 通过、9 忽略；固定包独立进程持锁，3,168 ms 返回 `windows024_owner_unknown`，无端口写入、新进程、监听或回执。 |
| 真实 GUI／PATH ocx 并发、宿主接续及端口回退 | blocked | `feature/024-team86-shared@5891cee8c29e1e1259ecb0a56327d46b30933518` 尚无上述共享接口。 |
| 同一 main SHA 双平台 CI 与 MSI／NSIS 摘要 | blocked | `main@9a452c37d3005119042d81ee1ae8f62c4920c4d0` 已作废。共享特性 SHA 的 Actions 46264124172 双后端通过，`build` 跳过。候选只有 EXE 和 smoke 证据。 |
| 环境准备、Doctor、真实启停 | blocked | 等同源 MSI／NSIS 及首次可信空闲。Start／Status／Stop 预算仍为 30／5／10 秒。 |
| 下载确认前零 GET、确认后同一 attemptId | blocked | 等候选兼容的 HTTPS 运行包供应及原生请求观测。已记录的 HTTP 404 HEAD 不计为 GET 证据。 |
| 清理 | pass（本轮只读核对） | 本轮无新产品或夹具进程，无新增残留。原失败证据保留，`marenben` RDP session 3 Active，保留 session 2 的 Node PID 16088 及 session 1 的 PID 20144。 |

远端治理 `docs/governance-main@ab7eebad5c644889ac179aab8dae9526ed68b93e`（TEAM90），共享交接 `docs/024-team88-shared@b58769f4483934b5549be773998da55f542c1616`。若接口或候选变更，先单次复验普通账户新绑定 HOME 的 5 秒 Status，再继续依赖验收。当前 `accepted:false`，W2／双 SID 与发布暂停。

## 普通权限进程归属补充证据

在 `15119` 的 Medium 令牌下，WTS 枚举同时列出两个对照 Node，但只返回本账户 PID 16088 的 SID。跨账户 PID 20144 没有 SID，CIM `GetOwnerSid` 对该 PID 返回 2。见 [探针命令及原始输出](windows-process-owner-probe.md)。这两个读取路径在当前实机均不能用来排除跨账户的不可读进程。产品首错和清理继续引用 r20，两个对照 Node 均保留。

共享线请回传覆盖创建入口与持久实例登记的 SHA。具体接线点是 `terminal_cli.rs::forward`／`forwarding_command`，使可创建实例的请求进入 GUI 使用的 `PortSettingsGuard`。`port.rs::StartPortPlan::commit` 在同一 guard 内提供回退。实例登记须在创建前落地，且宿主异常退出后仍能区分已确认空闲与未决归属。届时 Windows 可在 `windows_official_lifecycle024.rs::prove_managed_home_idle` 用当前 SID、已绑定 HOME、实例登记、锁和目标端口双栈监听取代全机同名扫描。应保留 PID-only、真实锁竞争、端口冲突、无法确认本 HOME 归属和超时的拒绝。

远端核对 `main@9a452c37d`、共享 `5891cee8c` 和 Windows `ff21b0d04` 均无变化。无新同源制品，当前 `accepted:false`。

## Windows MSVC 定向结果与共享接线交接

2026-12-01（Asia/Shanghai）。本轮要证伪的判断是：受管 HOME 的未决登记在宿主中断后仍拒绝后继启动，只有原 Job 正常整树退出并核实运行记录和监听均清空时才写入 `Closed`。同时检查进程回归能够通过公开的挂起创建入口构建并保留原断言。

Windows 源码 `feature/024-team86-shared@c16e13f3398c8aa8c7496fc8a13126b0235b14f8`。此次提交只修改 `test/windows024-native/tests/process.rs`。首轮 Cargo 退出 101，四处调用测试专用的 `OwnedRuntime::create_suspended` 时首先报 E0599。改用公开入口后，保留了双栈监听归属和两个运行记录缺席断言。产品离线测试曾因当前工具链缓存缺少 `rusqlite` 停止，使用已有 MSVC 依赖缓存重试通过。

原始日志 [original-logs.zip](windows-native-20261201/original-logs.zip) 含首次失败与全部重试。[SHA256SUMS.txt](windows-native-20261201/SHA256SUMS.txt) 记录七份日志及 ZIP 摘要。归档后从 ZIP 重新计算各成员的字节长度和摘要，全部匹配。

| 项目 | 状态 | 实测 |
| --- | --- | --- |
| 固定官方 2.99 面板与自动重启 | pass | Python → Node → Bun。面板 2,296 ms，自动重启 8,344 ms，Node／Bun 退出 75，无替代监听。HTTP 202 后直接父退出的反例保留运行记录，未观察到健康替代。禁止 breakaway 的 Job 中 detached 对照未离开原 Job。见 [面板与自动重启](../team88-20261130-official-restart/)及[父进程消失](../team88-20261130-post202-parent-loss/)证据。 |
| 原生进程 MSVC | pass | 退出 0，22 通过，2.03 秒。涵盖登记后未创建、挂起后未 Resume、Resume 后就绪前和就绪后四个宿主中断边界。后继拒绝未决代次。另有正常整树退出后读回 `Closed(1)`、退出 75 的单次替换预留，以及真实 `CreateProcessW` Win32 216 的未创建回退。 |
| 原生库 MSVC | pass | 退出 0，19 通过，1.23 秒。包含陈旧空闲观测不可改写登记。 |
| 产品生命周期 MSVC | pass（定向） | 退出 0，14 通过、10 忽略，7.30 秒。PID-only Status 1.0186 ms 返回 `Err(Unreachable)`，Start 1.1138 ms 返回 `windows024_owner_unknown`。独立宿主真实端口锁竞争约 3,001 ms 拒绝，锁宿主退出 77 后可重新取得锁。双栈未知监听、访问拒绝、超时及无启动副作用的定向断言通过。 |
| 普通桌面首次 Status | blocked（沿用 r20 失败） | `marenben`，2,413 ms，`can_start=false`；首错 `require_images_idle → OpenProcess(node.exe, 16088)` Win32 5。创建入口未闭合，生产仍保留镜像核验。相同前提未重跑。 |
| 真实 GUI／PATH `ocx` 并发、端口精确回退、中断后拒绝和正常启停 | blocked | 原生测试已覆盖未决登记和整树闭合。产品级仍等共享三处接口。Start／Status／Stop 维持 30／5／10 秒。 |
| 同源双平台 CI、MSI／NSIS | blocked | 远端 `main@9a452c37d3005119042d81ee1ae8f62c4920c4d0` 仍为作废候选。共享交接 `a06b5540e5c0b3e863d20d5526afe30b446672d6` 后未见接口提交。当前源码的 Actions PR 工作流查询和 combined-status 查询均未返回条目，暂未取得同源双平台通过及安装器摘要。 |
| 清理 | pass（本轮原生夹具） | 原生日志显示过程夹具退出并清理，本轮进程测试根 `ocxd024-process-128444-*` 回读无残留。强制夹具清理记录为 241／242，单列于正常退出证据。两处 11 月 30 日旧夹具目录、Node PID 16088／20144 及 `marenben` 账户保留。`marenben` session 3 回读为 `Disc`。 |

最终原生进程命令（MSVC x64）

```powershell
cargo test --manifest-path test/windows024-native/Cargo.toml --target x86_64-pc-windows-msvc --offline --locked --test process -- --nocapture --test-threads=1
```

产品定向过滤为 `--lib windows_official_lifecycle024`。ZIP 保留测试输出中的编译路径、忽略原因和原始退出信息。最终原生回归运行于 `15119` session 2 未提升令牌。

请共享集成线回传同一特性分支的以下三个接线点和源码 SHA。

1. `terminal_cli.rs::{forward, forwarding_command}` 将能创建或替换实例的生命周期请求转交 Desktop IPC，经 GUI 使用的同一 HOME 启动锁，覆盖终端、托盘和内部入口。已证实只读的命令保留参数、标准流和退出码。
2. `port.rs::StartPortPlan::commit` 提供同一 `PortSettingsGuard` 内可验证的提交与回退。确证未创建后，精确恢复端口文件原存在性、原字节与 revision 并读回，再撤销此次未决登记。回退未证实时保留未决状态。
3. 请指定 HOME 初始化的唯一写者，并在权威创建点调用 `Registration::provision_home`，使全新绑定根具有持久首次登记。已有根的记录缺失继续按归属未知处理。

接口到位后，Windows 接入并先用 `marenben`、全新绑定 HOME 与保留的跨账户 Node 做首次 Status。可信空闲通过后，同轮验证真实 GUI／PATH `ocx` 并发至多创建一次、两个端口初态的回退、四个中断边界以及正常启停。当前 `accepted:false`。W2、双 SID 与发布暂停。

## 补归档已绑定空 HOME 的原生判定日志

复用 2026-12-01 03:32–03:36（Asia/Shanghai）的 15119 本机 MSVC 日志。本次只归档和回读，未重跑。该轮日志没有记录完整的构建源码 SHA，不能作为当前远端头 c16e13f3398c8aa8c7496fc8a13126b0235b14f8 的同源产品验收。原始成功、失败和拒绝日志共五份，见 [original-logs.zip](windows-home-evidence-20261201/original-logs.zip) 和 [SHA256SUMS.txt](windows-home-evidence-20261201/SHA256SUMS.txt)。

| 项目 | 状态 | 实测 |
| --- | --- | --- |
| 已绑定空 HOME 原生判定 | pass（定向） | 归档内 MSVC 重试日志。判定耗时 2,440 ms，返回 Fresh，读取的端口 revision 一致，端口设置文件保持缺席。Cargo 退出 0，测试 1 通过。固定运行包准备在判定计时之前。 |
| PID-only、独立宿主持有端口锁、双栈未知监听 | pass（定向） | 归档内启动拒绝日志和双栈持锁日志 均退出 0。独立宿主持锁时默认端口与显式端口均拒绝，耗时 3,002／3,001 ms，宿主退出 77 后锁可重新取得。 |
| 首轮构建 | fail（已重试通过） | 首错 E0463，所选 rustc 找不到 MSVC 目标的 std，退出 101，未执行测试断言。原始失败日志与成功重试一并保留。 |
| 普通桌面首次生产 Status | blocked（沿用 r20） | marenben 实测 2,413 ms，can_start=false；首错为 require_images_idle → OpenProcess(node.exe, 16088)，Win32 5。原生 2,440 ms 来自单独判定用例。 |
| 清理 | pass（本轮回读） | 日志中的空 HOME 根与独立持锁根均已缺席。本次无新夹具。失败证据和跨会话 Node 对照继续保留。 |

远端回读代码仍为 c16e13f3398c8aa8c7496fc8a13126b0235b14f8，合同仍为 a06b5540e5c0b3e863d20d5526afe30b446672d6。上节三个共享接线点仍待接收。保持 30／5／10 秒预算及未知拒绝，accepted:false。


## 生产 HOME 首次登记接线点

在源码 c16e13f3398c8aa8c7496fc8a13126b0235b14f8 核对，Desktop 的 lib.rs 经 modules/data_root/bootstrap.rs::resolve_default_startup 进入 modules/data_root/startup_v2.rs::resolve_with_install。该函数持启动和数据根实例锁，在校验解析出的 HOME 后调用 create_private_dir_all(&home, 0o700)，随后设置权限。这个调用会合并「本次创建」与「既有目录」，返回到 Desktop 后已不能凭空目录证明首次创建。

请共享集成线指定 modules/data_root/startup_v2.rs::resolve_with_install 的唯一写者，在当前 HOME 创建点向 Windows 原语提供已校验的数据根、HOME 和安装根。Windows 的 Registration::provision_home 独占创建新目录并持久写入 Fresh 后读回校验。既有 HOME 只走登记核验，缺失、损坏或归属不明仍拒绝。当前代码没有生产调用点，未运行新的桌面验收，accepted:false。

## 12 月 1 日新版交接接收检查

已拉取治理 `ab7eebad5c644889ac179aab8dae9526ed68b93e`、共享交接 `e3a0ea92ff62f0cf5742d9d6862777b7bbde9087`、共享源码 `c16e13f3398c8aa8c7496fc8a13126b0235b14f8`、Windows 原生分支 `ff21b0d0410e8cbbfd4a76dce1cc6ce1a2f58d87` 和 `main@9a452c37d3005119042d81ee1ae8f62c4920c4d0`。新版交接采用当前用户受管 HOME 的首次空闲判定。共享源码尚未收到接线提交。

| 真实 Desktop 验收 | 状态 | 本轮核对 |
| --- | --- | --- |
| 保留跨账户 Node，全新 HOME 首次 Status ≤ 5 秒且允许启动 | blocked | `startup_v2.rs:333` 仍直接创建目录，生产入口尚未写入可信 Fresh。`prove_managed_home_idle` 仍调用全机镜像核验。沿用 r20 首错，2,413 ms，`OpenProcess(node.exe, 16088)` 返回 Win32 5。2,440 ms 的 Fresh 结果来自原生定向用例。 |
| 同 HOME 未完成启动记录，Status ≤ 5 秒显示未知并禁启 | blocked | 原生中断回归已通过，待由生产入口写入的 Pending 经真实 Desktop Status 验证。 |
| GUI 与 PATH `ocx` 并发启动同一 HOME，至多创建一个实例 | blocked | `terminal_cli.rs:916,953` 的 Windows 分支仍直接执行固定 Node 脚本，未将创建或替换请求转交 Desktop 的 HOME 锁与登记。 |
| 正常 Start／Status／Stop 与确证未创建时的端口回退 | blocked | `port.rs:245` 的 `StartPortPlan::commit` 仍只返回 `Snapshot`，缺在原 `PortSettingsGuard` 内恢复并读回原文件的接口。保留 30／5／10 秒。 |

本轮仅核对接口和会话，未运行产品或新增夹具。`marenben` session 3 为断开，Node PID 16088／20144 仍在。旧失败证据保留。收到共享 SHA 后按同一源码执行上述验收。当前 `accepted:false`，W2、双 SID 和发布暂停。

## TEAM88 首次登记写集交接

本轮共享接线由当前集成任务独占 modules/data_root/startup_v2.rs，仅在 resolve_with_install 的 HOME 创建点接入 Windows 首次登记。该任务同时承接合同已有共享写集和 Windows 原生接线。其他生产启动入口按合同既有路径复用。基线 c16e13f3398c8aa8c7496fc8a13126b0235b14f8，accepted:false。

## 2026-12-02 普通账户正式 PATH 并发验收的入口请求

接收源码 ec71fa48074b62bc91f2407a92eebe7bb9fbfd20，合同 7e990e36b39a285693483acd434f9f3330e309b4。marenben 的私密快照通过，10 个载荷文件核验成功，公开回执的 firstError 为 null。此次未切换绑定、登记用户 PATH 或启动服务。旧 Pending 窗口、其他账户 Node 和私密快照均保留。

固定源码的 Windows 沙箱在 terminal_cli_windows.rs::apply 拒绝修改实际用户 PATH。正常启动通过 startup_v2.rs::resolve_with_install 读取当前用户绑定。SettingsRoute.vue 的初始化只传当前 aggregateRoot.path，产品页面未找到传入另一个根的 switchTo 调用。Tauri 已注册 switch_data_root；另一个入口 ocxd data-root switch 需通过 IPC，Windows 的 preferences.rs 禁用公开 CLI 控制面，ipc/service.rs::execute 在此条件下返回 AccessDenied。这是源码核对结果，本轮没有发起实机切换。

请 Mac／共享接线负责人给出固定候选支持的普通权限操作，使真实 GUI 与正式登记的 PATH ocx 可以选中同一隔离 HOME 并恢复。如果固定候选无此操作，请在 Git 明确最小改动及唯一写者，回交可验证 SHA。可评估复用现有受保护的 reference_only 切换与目标根初始化入口；保留 Windows 沙箱的 PATH 限制。

真实 GUI／PATH 并发、服务 PID 与端口、正常 Start／Status／Stop、登记撤销与实机绑定还原均待验。已测环境就绪后的空闲为 3290.5 ms，未完成登记拒绝为 3915.5 和 3068 ms。首次冷开 1.4 ms 返回 canStart=false，首错 fresh: unexpected can_start。accepted:false。[快照与绑定往返证据](../team88-ec71-desktop-20261202/normal-roundtrip.md)
