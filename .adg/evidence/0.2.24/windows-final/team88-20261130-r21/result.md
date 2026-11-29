# TEAM88 Windows 定向回归 r21

`accepted:false`。2026-11-30，Windows 代码基线 5891cee8c29e1e1259ecb0a56327d46b30933518，定向回归提交 ff21b0d0410e8cbbfd4a76dce1cc6ce1a2f58d87。待证伪判断：同名进程的镜像不可查询且归属未能独立排除时，Start 应在写入端口或创建进程之前拒绝；拒绝保持 HOME、端口设置、监听和启动回执原样。

| 项目 | 状态 | 结果 |
| --- | --- | --- |
| 普通账户全新绑定 HOME 首次 Status | fail（复用 r20） | marenben Medium、RDP session 3，2,413 ms，Err(Unreachable)，can_start=false。首错为 process.rs::require_images_idle 打开 session 2 的 node.exe PID 16088，Win32 5。未进入 Start。 |
| 独立挂起组件与拒绝组 | pass | MSVC x64 退出 0，13 通过、0 失败、9 忽略，harness 7.28 秒。唯一命名夹具 PID 117844 在创建前及清理后扫描通过，挂起时镜像查询 Win32 5。覆盖 PID-only、争锁、双栈未知监听和预算耗尽。独立宿主 PID 114388 持锁时两次 Start 均在约 3,002 ms 拒绝。 |
| 固定包 Start 拒绝 | pass | 15119 session 2，harness 1 通过，退出 0。首个拒绝来自现场 PID 20144 的 Win32 5，Start 3,168 ms 返回 windows024_owner_unknown。设置与 HOME 成员未新增，锁无残留，无新增子进程、监听或启动回执。夹具 PID 115292 自身也独立查询得到 Win32 5。 |
| 真实 GUI 与 PATH ocx 并发、异常退出接续、端口回退 | blocked | 持锁边界与共享交付项见 [接收回执](../team88-shared-20261129/windows-receive.md)。 |
| 普通账户真实 Start → Status → Stop 与同源安装器 | blocked | 首次 Status 未确认空闲，main 仍为作废版本，缺同源 MSI／NSIS。保留 30／5／10 秒。 |

普通账户首次 Status 证据复用 [r20](../team88-20261129-r20/result.md)。本轮两个 EXE / Cargo 回归均未启动旧候选产品。固定包回归复用原官方 2.99.0 归档字节，归档 SHA-256 14ef6025a9554e9b37ae2bce0c32d6206a4f82ccacb3d07ade20d5e3adaacba7，清单 SHA-256 42539a22dde96977d7575077d3e27e4537fe2794a46c07c565a73cedb7a11a1a，测试 EXE SHA-256 7eec37ce6d29e81adbfe767ddef88d0d2c050777acb72ee14138b6a923200785。

首轮固定包回归退出 101，首断言 `selected-image-query-denied: Start wrote a HOME record`，差异为 codex-client。旧失败同时采集 Status 和 Start，HOME 比较不能归因于单个操作。本轮拆开夹具工作目录与被测 HOME，固定包用例仅断言 Start；Status 首错沿用 r20。r1 原日志与失败目录 C:/Users/15119/ocxd024-team88-start-denials-kPQJbC 保留。

清理复核：PID 115292、117844 的受控挂起进程退出 242，Job active 为 0；PID 114388 退出 77，端口锁可重新获取。三个 PID 和成功夹具目录均已核为缺席。强制夹具清理单独计量，普通 Stop／Closed 未执行。对照 Node PID 16088（session 2）和 20144（session 1）仍在，marenben RDP session 3 保留。未做 W2、双 SID 或发布。

| 原始日志 | SHA-256 |
| --- | --- |
| [MSVC 定向组](team88-image-scan-msvc-r2.log) | 52f132e053c8b4ca658f2b959e1826748efdb8356aae11fa36c1868710e8a7a4 |
| [固定包拒绝](team88-pinned-image-denial-msvc-r2.log) | 1e1acdc0e44a6666c35fbfc23bc6c27a835013b59f070139907b040804cdf6f7 |
| [旧失败](native-selected-image-fixture-team88-msvc-r1.log) | 331a004772db9297a6479ffbc0f9d24771b5c12da4bb6f05cc6db5a5728ad3f0 |
