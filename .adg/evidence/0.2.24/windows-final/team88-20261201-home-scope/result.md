# TEAM88 Windows 受管 HOME 定向交接

源码 feature/024-team86-shared@7833fcbdcc49f604a745195804152300729ef968，accepted:false。Windows MSVC，开发账户 15119。原包 2.99.0 SHA-256 为 14ef6025a9554e9b37ae2bce0c32d6206a4f82ccacb3d07ade20d5e3adaacba7。安装器摘要待同一 main 提交的双平台 CI 和候选制品。

| 验证项 | 结果及证据 |
|---|---|
| 已绑定新 HOME，存在映像不可读的无关 Node | pass。3004 ms，Stopped、can_start=true。相同 HOME 加入 Pending 后 2933 ms 返回 Unreachable、can_start=false。见 fresh-pending-r2.txt。测试进程返回 0。 |
| Start 拒绝且无端口设置写入、新子进程、新监听或启动日志 | pass。PID-only 1 ms，端口锁 3002 ms，指定端口且锁被占用 3016 ms，缺登记 4149 ms，Pending 3751 ms。见 denials-r2.txt，2/2。 |
| 双栈未知监听、过期请求、跨宿主持锁、Restart 端口 HOME 等 | pass。final-native.txt 中 11 项通过、5 项默认忽略。固定包及子宿主用例按各自入口执行。 |
| IPC、终端分派及原包只读命令 | pass。final-ipc.txt 49/49。deadline-cli.log 含固定包命令对照，9/9。deadline-bin.log 两个入口共 4 项通过。最终合并后的分派过滤器 final-cli.txt 为 10 项通过、1 项默认忽略。各成功命令退出码均为 0。 |
| 创建失败端口回退及宿主退出后拒绝 | 复用 0f9ca5f76 与文档 64a9de3af 的已测结果。 |
| 真实普通桌面首次 Status、真实 GUI 与 PATH ocx 同时启动、正常 Start/Status/Stop、Doctor 和下载确认 | 待同源候选。保留 30/5/10 秒预算。marenben 的既有失败是 2413 ms 因跨会话进程不可读而拒绝。开发账户原生用例未替代该桌面结果。 |

首错与清理：开发测试首次并行链接遇 LNK1104，后改为串行完成。首轮拒绝夹具路径错误 Win32 123，修正路径后通过，两处失败目录 ocxd024-team88-start-denials-q4v4Z9、ocxd024-team88-start-denials-efJZNm 保留。终端原包对照首次失败见 tests.log、fixture.log，最终结果见 deadline-cli.log。成功夹具的删除见原日志。不可读 Node 夹具 PID 15832 以 242 清理，Job 活跃进程数为 0；仅计测试清理。既有跨账户 Node 未作操作。真实普通桌面与候选测试未产生本轮清理结果。
