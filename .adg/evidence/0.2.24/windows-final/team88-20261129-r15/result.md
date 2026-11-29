# TEAM88 Windows 原生空闲检查与启动拒绝

accepted:false

待证伪判断：共用受管程序和进程核验后，原生 Start 仍在仅有 PID、锁竞争、进程身份未知、未知监听或预算耗尽时拒绝，且不写端口设置、不创建子进程或监听、不产生启动回执。

源码 f8bcc79ee812324581c5d6c6cf0d8bc58a82ff9d。Windows x64 MSVC 编译并运行了该差异。测试输入为留档的官方 2.99.0 运行包。

| 检查 | 状态 | 观测 |
| --- | --- | --- |
| 已绑定全新 HOME 在 5 秒内证明空闲 | fail（复用 r11） | 3,188 ms 返回 Unreachable，can_start=false，Cargo 退出 101。首个失败断言为 bound empty HOME did not prove idle: Err(Unreachable)。PID 20144 仍在，未复跑正例。 |
| PID-only | pass | 固定运行包用例 0 ms 拒绝，新 HOME 状态用例返回 Unreachable。无设置写入、新子进程、监听、启动日志或记录变化。 |
| 保存端口选择与显式端口两条路由的写锁竞争 | pass | 分别在 3,001 ms 和 3,002 ms 返回 TargetLockTimeout，原锁上限 3,000 ms。无设置写入、新子进程、监听或启动日志。 |
| 独立宿主持锁及退出 | pass（锁回归） | Start 在 3,001 ms 被拒。持锁测试宿主退出码 77，退出后可重新取得设置锁。实际 Start 已创建子进程但启动事实尚不可读的窗口未覆盖。 |
| 进程访问拒绝 | pass（宿主现存进程） | 3,268 ms 拒绝，无设置写入、新子进程、监听或启动日志。生产检查首先遇到 node.exe PID 20144 的 Win32 5。夹具 PID 8324 的独立查询也返回 Win32 5，生产扫描未走到该夹具。 |
| 未知 IPv4／IPv6 监听 | pass | Start 分别在 1 ms 和 2 ms 拒绝，端口设置和原监听保留，无新锁。Status 的双栈拒绝也通过。 |
| 预算耗尽 | pass | 定向夹具在 250 ms 到期后返回 Timeout，未进入写端口或启动。生产预算仍为 Start／Status／Stop 30／5／10 秒。 |
| 清理 | pass（本轮夹具） | 三个固定运行包目录及独立宿主夹具已删除，PID 8324 和 78440 已退出。保留两个历史目录及 PID 20144。测试进程 forced 242 不计正常 Stop 或 Closed。 |

固定运行包回归执行 3 项，Cargo 退出 0。相关回归另执行 7 项，Cargo 退出 0。原始日志首行记录命令与筛选。

- [固定运行包原始输出](pinned-tests.log) SHA-256 adb947ba3ce753d7756c9a0c44c1ee06b58bc7cda2b5c7eccf834df85dd12a9c。
- [相关回归原始输出](related-tests.log) SHA-256 f24e7c77934099e7b6a62972fedaa44cbbbd3d9aaeb821b8f213b3182e9f7de7。
- [清理复核](cleanup.log) SHA-256 2e36f76b35e60a95977efb4d1817abbe6647a62777d8cddfa39b680db386ed6a。
- [空 HOME 首次失败与实测命令](../team88-20261129-r11/result.md)。

共享分支仍为 d4d5c07a56b7610e0de0ecde907d2f09a2680114。跨宿主生产验收依赖 fetch_inner_at 传入实际绑定 Desktop data root 与可复查的 mutation gate，沿用原截止，以及 prepare_start 提供复用调用方 guard 的锁内选端口和提交接口。首个宿主异常退出后，未知创建状态仍须可被识别并拒绝。详见[共享交接](../team88-20261128-r1/shared-interface-handoff.md)。同源码双平台 CI、MSI／NSIS 摘要和普通账户整轮实测待交付。
