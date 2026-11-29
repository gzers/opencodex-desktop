# TEAM88 Windows Status 端口设置锁复核

accepted:false

待证伪判断：如果另一宿主在 Status 两次读取之间取得并释放端口设置锁，Status 可能误认端口状态稳定。有现成锁文件时，应在同一把锁下完成观察。锁文件缺席时，Status 保持只读，并在返回前检查该锁仍缺席。

源码 `e30fbdff9e7908815f8f026a706bf2129d913934`。Windows x64 MSVC 使用上述提交的同一工作区差异编译。

| 检查 | 状态 | 结果 |
| --- | --- | --- |
| 写锁在两次 Status 读取之间出现并释放 | pass | 缺席分支拒绝返回空闲，无设置写入。存在分支持锁阻止写者，释放后可重新取锁。Cargo 退出 0，实际执行 1 项。 |
| 锁竞争、超时及未知双栈监听 | pass | Status 在锁竞争和 IPv4／IPv6 未知监听下返回不可达，在耗尽预算时返回 Timeout。Start 的锁预算及双栈监听拒绝回归通过。原设置与监听端点保持不变。测试进程退出 0，实际执行 3 项。 |
| 已绑定空 HOME 的首次 Status | fail（复用 r11） | 3,188 ms 返回 Unreachable，Cargo 退出 101。首错是 OpenProcess 查询 PID 20144 返回 Win32 5，无法确认其镜像身份。 |
| 本轮清理 | pass | 三个按前缀创建的夹具目录计数均为 0，同一测试二进制进程计数为 0。 |

- [编译与新增回归原始输出](cargo-test.log) SHA-256 `035ac0260e6f0e496f8bbe6e57294232db1d6ce1fb3449703bcefc46928b3c4c`。
- [受影响回归原始输出](related-tests.log) SHA-256 `c77edaf5992fdb8d1559721f358ff582f82417b610ffe7de5e96482fdd36740f`。开头是一次误带 --ignored 的筛选，执行 0 项。随后修正筛选的实际执行为 3 项。
- [清理复核原始输出](cleanup.log) SHA-256 `3b390b557eceec680dd47395d27cddbec8d6821b8b77e5510ae929d1a50c9c03`。

共享线 `d4d5c07a56b7610e0de0ecde907d2f09a2680114` 的两个接口仍按[原交接](../team88-20261128-r1/shared-interface-handoff.md)处理。全新 HOME 正向验收与 GUI／CLI 双宿主创建边界仍未通过生产验收。同源码 CI、MSI／NSIS 和普通桌面验收待完成。历史失败见 [r11](../team88-20261129-r11/result.md)。
