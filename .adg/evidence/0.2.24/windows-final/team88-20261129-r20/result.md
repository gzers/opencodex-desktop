# TEAM88 普通桌面首次 Status

验收为 `accepted:false`。待证伪判断是保留不可读对照进程 PID 20144 后，普通用户在全新绑定 HOME 中可于 5 秒内可信地确认空闲。

- 实际上下文为 marenben、RDP session 3、Medium，源码为 5891cee8c29e1e1259ecb0a56327d46b30933518。绑定夹具建在用户 Profile，固定 2.99.0 运行包完成准备后才开始计时。旧 9a452c37d 产品未启动。
- 执行 `powershell.exe -NoProfile -File "C:\Users\Public\ocx-team88-native-status-5891cee8-r1\run-team88-native-status.ps1"`。测试过滤器和参数原样见 [started.json](started.json)，OCXD024_STATUS_TRACE=1。全测试 174.59 秒包含夹具准备与清理，Status 单独耗时 2,413 ms。
- 首次 Status **fail**。结果 Err(Unreachable)，can_start=false。首个拒绝位置为 windows_official_runtime024/process.rs::require_images_idle 的 OpenProcess(node.exe, 16088)，Win32 5（PermissionDenied）。只读回查显示 PID 16088 位于 session 2，PID 20144 位于 session 1。两者均保留。
- 首断言为 `bound empty HOME did not prove idle: Err(Unreachable)`。Rust harness 报 0 passed、1 failed。启动器的原始 exitCode 为 null，firstLauncherError 亦为 null，数值退出码未采集。旧 r16 的 101 属于另一轮测试。
- 空闲未证实，按约结束本组。未触发 Start，没有从这条 Status 用例推导 GUI／CLI 拒绝无副作用的结论。Start／Status／Stop 生产预算仍为 30／5／10 秒，W2、双 SID、发布保持暂停。
- 夹具 C:\Users\marenben\ocxd024-team88-idle-H1ehVm 已移除，原账户及 Profile 保留。独立回查未发现测试 PID 22928 或其直接子进程。原始现场及本次回执均保留。见 [原始 stdout](stdout.log)、[原始 stderr](stderr.log)、[结果回执](result.json)、[清理回读](cleanup-readback.json)。

下一次实机复验依赖创建入口覆盖与每 HOME 的可信持久登记。共享线负责 terminal_cli.rs::forward 和 forwarding_command，Windows 负责同一端口锁内的原生准入和后继状态。保持对归属未知的拒绝。特性 SHA 的双平台测试通过，build 跳过。main 仍是已作废的 9a452c37d，新 MSI／NSIS 及下载确认、Doctor、实机启停待验。
