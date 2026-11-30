# TEAM88 Windows 宿主异常退出后的未决登记

2026-11-30。`accepted:false`。源码 `b39b123df7558e1726e676b1c37cb690acdef534`，仅修改独立原生测试。测试源码 Git blob `ec841fb1aca41beaabcf4eee8d334cadd4bda973` 与提交一致。

待证伪判断是写入 `Pending` 的宿主突然退出并释放句柄后，后继宿主会把 HOME 当作空闲或可开启新代次。

| 项目 | 结果 | 观测 |
| --- | --- | --- |
| 独立宿主写入后异常退出 | pass | 夹具宿主 PID 122684 写入第一代登记，携记录写句柄直接退出 73。 |
| 后继读回与拒绝 | pass | 重新打开成功，读回 `Pending(1)`，开启新代次返回 `PermissionDenied: unresolved registration`。首轮读回到拒绝为 537 微秒，拒绝后仍为 `Pending(1)`。 |
| MSVC 登记定向回归 | pass | `registration_` 共 5 项通过，退出 0。测试 80 毫秒，命令总耗时 3,321 毫秒。 |
| 夹具清理 | pass | 无端口设置文件、官方 PID／端口记录或测试宿主 TCP 行。测试确认夹具根已删除，后续只读核对未发现对应 PID 或本类夹具目录。 |
| 生产接线和普通桌面验收 | blocked | 共享分支仍缺权威 HOME 首次创建接点、同锁精确端口回退和全入口启动／替换分发。`marenben` session 3 为断开。 |

第一条命令因默认 GNU 工具链缺 `dlltool.exe` 退出 101。第二条命令给 GNU 工具链传入 MSVC 目标，因缺目标 `core` 再次退出 101。使用项目已装的原生 MSVC Cargo 和 Rust 后通过。三次命令与原始输出均保留，未出现测试断言失败。

此回归的拒绝发生在登记原语。生产 GUI／CLI 未消费该登记，未验证由生产宿主中断后的状态投影。接口缺口沿用 `d59636a240b8e8994a8b17d90574c60f2c2c5604`。`modules/data_root/startup_v2.rs::resolve_with_install` 需要把权威首次创建交给原生登记。`modules/runtime/port.rs` 需要在原 `PortSettingsGuard` 持有期间恢复并读回端口设置原始存在性、字节及 revision。`terminal_cli.rs::{forward,forwarding_command}` 及 IPC 需要把创建和替换请求转给同一 HOME 锁的受管宿主，或在创建前明确拒绝。Start／Status／Stop 仍按 30／5／10 秒验证，W2、双 SID 和发布保持暂停。
