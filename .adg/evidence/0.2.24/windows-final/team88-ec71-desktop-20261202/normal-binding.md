# 普通模式 PATH 并发验收前提

源码 ec71fa480，交接 7e990e36b，accepted:false。

补归档 desktop-r2/ready-pending-r2-20261202T0123009480890Z.json，SHA-256 为 81214C6C0F9746555FFD7FA0E05158D8D2DC8184EAA4A2F80033B527F2B0F8B5。同一 HOME 在前一回执已被置为 Pending(1)。这次观察器仍要求初始 Fresh，首错为 `readyRefresh: unexpected can_start`。实际 GUI 请求返回 unreachable、canStart=false，IPC 3032.9 ms，点击至未知界面 3068 ms。保留观察器失败，不增加独立用例数。没有发起 Start。

之前的 normalAnchorPresent 实际只检查了用户目录下 .codex-desktop 是否存在。正常模式 selected_binding 从 desktop/manager-location.json 读 activeRoot，Windows validate_record 校验完整上下文及命令路径。显式沙箱的 apply 在改写账户 PATH 前拒绝。开发账户读取 marenben 正常模式指针得到 Access denied，无法判定原账户当前绑定和命令登记的归属。仅目录存在不能证明已有日常绑定，也不能证明该目录可作为可销毁夹具。

fixture/read-normal-binding.ps1 供原账户只读核对命令解析、正常模式位置和默认目录登记。非默认位置只分类，不跟随到其它数据根。回执只包含状态和比对结果，不能代替产品的登记校验。Windows PowerShell 5.1 在开发账户运行按预期于身份检查退出 1。接续时先消费该回执，再决定正常模式独立夹具是否可用。

进程查询仍可见 Desktop 23508/session 3 和跨账户 Node 20144/session 1。已留存 Pending 文件与失败原件；未改 PATH，未测服务 PID、端口或正常 Stop。本次没有构建或签收安装器。

## 2026-12-02 普通账户绑定回执

marenben 在会话 3 完成只读核对，firstError=null。原件 desktop-r2/normal-binding-20261202T0131392337385Z.json，SHA-256 为 AD189152806707BE92EC69DD1C10F5A6C98AF3EB62B2E9120DE00901C77E5415。当前普通 PowerShell 的 PATH 中解析到 0 个 ocx，正常模式指针指向非默认位置（other-location）。探针按设计止于位置分类，该位置的内容、归属以及其中是否有历史登记均未核实。

真实 GUI 与 PATH ocx 并发仍为 blocked。独立空闲 HOME 和指向它的可执行 PATH 入口均未在正常模式下证实。请环境提供方提供一个已有、可用于测试的普通账户环境（可位于独立 Windows 测试机），允许在其正常模式登记及还原 PATH；若沿用本机 marenben，则需先确认既有非默认位置归属及可用于独立测试的绑定切换和还原范围。复验时保留另一账户 Node。本次只读采集没有写 PATH、切换绑定或启动服务。并发创建数、服务 PID、端口及正常启停耗时仍无实测值。accepted:false。
