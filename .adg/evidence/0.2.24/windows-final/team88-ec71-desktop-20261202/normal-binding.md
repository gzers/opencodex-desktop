# 普通模式 PATH 并发验收前提

源码 ec71fa480，交接 7e990e36b，accepted:false。

补归档 desktop-r2/ready-pending-r2-20261202T0123009480890Z.json，SHA-256 为 81214C6C0F9746555FFD7FA0E05158D8D2DC8184EAA4A2F80033B527F2B0F8B5。同一 HOME 在前一回执已被置为 Pending(1)。这次观察器仍要求初始 Fresh，首错为 `readyRefresh: unexpected can_start`。实际 GUI 请求返回 unreachable、canStart=false，IPC 3032.9 ms，点击至未知界面 3068 ms。保留观察器失败，不增加独立用例数。没有发起 Start。

之前的 normalAnchorPresent 实际只检查了用户目录下 .codex-desktop 是否存在。正常模式 selected_binding 从 desktop/manager-location.json 读 activeRoot，Windows validate_record 校验完整上下文及命令路径。显式沙箱的 apply 在改写账户 PATH 前拒绝。开发账户读取 marenben 正常模式指针得到 Access denied，无法判定原账户当前绑定和命令登记的归属。仅目录存在不能证明已有日常绑定，也不能证明该目录可作为可销毁夹具。

fixture/read-normal-binding.ps1 供原账户只读核对命令解析、正常模式位置和默认目录登记。非默认位置只分类，不跟随到其它数据根。回执只包含状态和比对结果，不能代替产品的登记校验。Windows PowerShell 5.1 在开发账户运行按预期于身份检查退出 1。接续时先消费该回执，再决定正常模式独立夹具是否可用。

进程查询仍可见 Desktop 23508/session 3 和跨账户 Node 20144/session 1。已留存 Pending 文件与失败原件；未改 PATH，未测服务 PID、端口或正常 Stop。本次没有构建或签收安装器。

## 2026-12-02 普通账户绑定回执

marenben 在会话 3 完成只读核对，firstError=null。原件 desktop-r2/normal-binding-20261202T0131392337385Z.json，SHA-256 为 AD189152806707BE92EC69DD1C10F5A6C98AF3EB62B2E9120DE00901C77E5415。该次普通 PowerShell 从 PATH 解析到 0 个 ocx。脚本将 activeRoot 记为 other-location，因此跳过了默认目录的登记检查。

用户在同一账户手工读回 activeRoot 为 \?C:Usersmarenben.codex-desktop，指向默认目录。上一版探针按字符串直接比较导致误判。缺少登记字段表示未检查。r2 修正了位置和命令登记中的路径比较。Windows PowerShell 5.1 的 24 个双向路径断言通过，覆盖前缀、大小写、尾分隔符、邻目录、异盘、相对路径、设备路径、UNC 和父目录分量。部署的只读探针 SHA-256 为 555F8506CE80ADB5B764DC71213269E28CA5E0E8A60D0CD4EF8AE7F8415DCA19。

真实 GUI 与 PATH ocx 并发仍为 blocked。待原账户 r2 回执确认默认目录的元数据、登记和未完成事务，再决定独立夹具是否可用。默认目录的归属不能证明其内容可作为测试残留清理。并发创建数、服务 PID、端口及正常启停耗时仍无实测值。accepted:false。

## 2026-12-02 默认目录登记复核结果

原件 desktop-r2/normal-binding-r2-20261202T0138556359270Z.json，SHA-256 为 CF077F07D9792D576CE837B90ADD6111609F3DF4C7D9D2EB05A6F2998FD2C7BA。marenben 会话 3 返回 firstError=null。指针命中默认目录，data-root.json 存在；没有 terminal-cli.json 或 terminal-cli.pending.json，当前 PowerShell 解析到 0 个 ocx。此处的 pending 指终端登记事务，与先前服务启动的 Pending(1) 是不同的记录。

真实并发仍为 blocked，缺少同一测试 HOME 的正常模式终端登记。使用当前账户继续，将涉及临时切换已使用的默认绑定并登记实际用户 PATH，需要确认该实施范围。仅在确认范围、验证可还原且测试 HOME 已证明空闲后，才可对其发起并发启动。只读复核未写绑定或 PATH，未创建服务实例。旧现场保留，accepted:false。
