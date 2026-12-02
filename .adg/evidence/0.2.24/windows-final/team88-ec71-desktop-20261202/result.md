# TEAM88 Windows 普通桌面验收准备

源码 `ec71fa48074b62bc91f2407a92eebe7bb9fbfd20`，交接 `7e990e36b3`。accepted:false。

| 项目 | 本轮结果 |
|---|---|
| UI、MSVC Desktop、ocx、ocxd 构建 | pass，构建日志与十个程序文件的 SHA-256 见本目录 |
| 真实普通桌面 Fresh 首次 Status | blocked，marenben 会话 3 断开，尚无耗时 |
| 同 HOME 的 Pending(1) 再查 Status | blocked，等待同一桌面的 Fresh 前提 |
| 真实 GUI 与已登记 PATH ocx 并发 | blocked，等待独立正常模式 HOME 证明空闲及真实 PATH 登记 |
| Start／Status／Stop、服务 PID、端口、创建次数 | 未执行，预算 30／5／10 秒 |
| 清理 | 已逐文件核对并移除构建时暂存的四个运行包输入。Public 入口保留待测。本轮未执行用户 PATH 登记，尚无普通账户 PATH 回读或夹具清理回执。 |

本轮在开发账户执行入口，按身份保护预期退出 1，未创建普通用户测试目录。普通桌面无产品首错。跨账户 Node 的 PID 与会话见 preflight.json。既有原生回执沿用交接引用。

普通桌面运行 run-team88.ps1。脚本以真实 WebView 的首次 Status 请求和回执、同一时钟的按钮采样计时。Fresh 通过后，在端口锁内将同一 HOME 原生登记推进 Pending(1)，通过概览刷新再测未知和禁启。记录失败时保留原始目录。第三项单独用正常模式和真实终端入口验收。
## 12 月 2 日普通桌面第一轮

marenben（session 3）在另一账户的 Node PID 20144（session 1）运行时启动固定源码 Desktop PID 122284。Desktop 在 setup 阶段退出。原生 stderr 的首错为 `resolve v2 user directory; private object requires an explicit protected two-principal DACL`。脚本用默认继承权限创建 program，固定源码 prepare_windows_managed_home 要求该目录满足私有目录契约。随后观察器连接本地 CDP 端口 57288 被拒，退出 1。该端口仅用于观测。原始回执在 desktop-r1/。

| 验收项 | 本轮结果 |
|---|---|
| 新 HOME 首次 Status、同 HOME Pending(1) | blocked，Desktop 初始化失败，无 Status 请求、耗时或按钮回执 |
| 真实 GUI 与登记 PATH ocx 并发及启停 | blocked，未确认空闲，未执行。普通模式日常 anchor 已存在 |
| PATH 和清理 | 普通用户 PATH 前后摘要一致，测试 Desktop 122284 与观察器 130460 退出，保留失败沙箱。跨账户 Node 20144 仍在 |

修正夹具入口 fixture/run-team88-r2.ps1 在复制载荷前，使用创建时安全描述符为两个新测试目录设置当前 SID 和 SYSTEM 的权限，校验实际 owner/DACL。Windows PowerShell 5.1.26100.33438 在开发账户临时目录通过创建、权限回读、清理测试（退出 0）。未更改产品，普通桌面 r2 实测待回。accepted:false。

## 12 月 2 日普通桌面第二轮

修正夹具权限后 Desktop 已启动。原始回执见 desktop-r2/。marenben 会话 3，Desktop PID 23508，另一账户 Node PID 20144 在会话 1。真实 GUI 首个 get_status_snapshot 在 1.4 ms 返回 not_found / unreachable，can_start=false，首个失败断言 fresh: unexpected can_start。在请求后 28.4 ms 的采样没有可用启动按钮。观察器退出 1，当时 nativeStages 为空，记录止于初始化；尚无证据说明运行包是否随后准备完成。没有把这次快速返回计为空闲通过。

未写 Pending(1)，GUI 与登记 PATH ocx 并发、服务 PID/端口及正常启停仍未测。用户 PATH 前后 SHA-256 一致。开发账户只读进程核对时，观察器 PID 158788 已退出，Desktop 23508 与 Node 20144 仍在；保留失败目录。开发账户无法读取该普通账户沙箱的后续 app.log。fixture/read-team88-r2.ps1 在原账户只读采集同一实例的运行版本选择和后续日志。accepted:false。

## 12 月 2 日运行环境就绪后的回读

Desktop 23508 在 00:46:41.649 UTC 启动，00:49:55.921 UTC 记录随包环境校验完成，相隔 194.272 秒。固定运行包版本为 2.99.0。此后用户截图的最近事件在本机时间 08:50:03 显示「未运行」，概览出现启动按钮。首次请求仍按原断言记 fail；截图没有给出环境就绪后请求的耗时。应用日志、运行包选择、原始采集文件摘要及大小见 desktop-r2/late-readback.json，界面见 desktop-r2/idle-screen.png。原始采集文件保留在本机回执目录。

同一桌面的就绪后刷新和 Pending(1) 验证入口为 fixture/run-ready-pending.ps1。普通账户回执尚缺。GUI 与已登记 PATH ocx 并发、真实启停及夹具清理仍待验。accepted:false。

## 12 月 2 日就绪后首次刷新采集

原始回执 desktop-r2/ready-pending-20261202T0102351028253Z.json。真实 GUI 的状态请求在 12.4 ms 返回错误码 14，没有 canStart 值。请求后 29 ms 仍显示上次的启动按钮。首错为观察器的 readyRefresh: Status IPC error，观察器在第一条错误退出，未采满 5 秒，未写 Pending、未启动实例。固定源码的前端遇到 code 14 且消息包含 status_sample_in_progress 时会等待 200 ms 再查；此回执未保存消息，不能确定实际重试或最终状态。

fixture/run-ready-pending-r2.ps1 和 fixture/observe-ready-pending-r2.mjs 改为记录错误消息及界面自行发起的后续请求，从同一次点击起计 5 秒。PowerShell 5.1 解析、Node 语法检查和五项观察器回放通过；真实普通桌面回执待采。保留普通账户现场和旧原件。并发、正常启停和最终清理仍待验证。accepted:false。

## 12 月 2 日就绪后空闲与未完成登记实测

固定源码 ec71fa480，marenben 普通桌面会话 3，Desktop 23508。原始回执 desktop-r2/ready-pending-r2-20261202T0111021398028Z.json。观察器已连接真实界面，两个请求均由 GUI 发起，firstError=null。

| 条件 | Status 往返 | 从点击到界面采样 | 实际结果 |
|---|---:|---:|---|
| 同一隔离 HOME 的本地运行包已就绪，登记为空 | 3280.4 ms | 3290.5 ms | pass，stopped，canStart=true，启动可用 |
| 在该 HOME 启动锁内确认 Fresh → Pending(1) 后刷新 | 3891.8 ms | 3915.5 ms | pass，unreachable，canStart=false，界面显示未知，提供重试和诊断，无启动按钮 |

首次冷开请求仍为 fail（runtime:not_found，canStart=false），本轮两次就绪后刷新均满足 5 秒。未点击启动，无服务 PID、运行端口或正常 Stop 耗时。GUI 与登记 PATH ocx 并发仍 blocked：显式沙箱不能登记用户 PATH，普通账户回执 normalAnchorPresent=true，当前无独立的普通模式登记环境。未进行 PATH 登记；上次 PATH 前后摘要相同。本次只读进程核对仍有 Desktop 23508/session 3 和另一账户 Node 20144/session 1。保留 Pending 夹具、失败原件及 Public 输入；未完成最终清理。accepted:false。

## 首次 Status 的返回原因（固定源码与原始回执对照）

固定源码 ec71fa480 的 commands/mod.rs 中，get_status_snapshot_with_collector 取得采集器后刷新并返回快照。desktop-r2/team88-ec71-20261202T0046378209324Z-ipc.json 的首个 GUI 请求正常收到快照，耗时 1.4 ms，字段组合为 not_found、failure=unreachable、canStart=false。此处记录的是采集错误随快照返回；没有发生 5 秒超时。

modules/status/mod.rs 的 StatusCollector::refresh_with_deadline 将采集失败且 source_unknown() 为假、resolved() 为假的情况映射为 NotFound。infrastructure/status_source.rs 的 OfficialStatusSource::resolved 要求运行入口已解析且路径指向文件；StatusCollector::snapshot 仅使用采集成功的空闲证据允许启动。因此可以定位到生成快照时，运行入口尚未被确认存在。首轮没有内部阶段记录，无法再区分当时未解析出路径、文件尚不可见或 fetch_inner_at 内首先返回的分支。此回执没有证明跨会话 Node 导致拒绝。

同一 Desktop 的 late-readback.json 记录本地环境在启动后 194.272 秒校验完成。其后的真实 GUI 操作至界面采样分别为 3290.5 ms（空闲、可启动）及 3915.5 ms（Pending、禁启）。保留原首错 fresh: unexpected can_start。该结论复用原始数据，本次没有发起服务启动，正常启停和 GUI／PATH ocx 并发仍待实测。accepted:false。
