# TEAM88 Windows 独立宿主端口锁回归

accepted:false

待证伪判断：独立进程持有端口设置锁时，Windows Start 在锁预算内拒绝，并保持设置、HOME、启动准备和 Owner 无变化。宿主跳过 Rust Drop 退出后可重新取锁。

源码 `f6343bec0b70a52f892a3c5b00a5a045db2d1a1a`。测试时使用 `715146b7db60c9e141e9c953086738b1fbf575f1` 加该提交的测试差异。Windows x64 MSVC，15119 session 2。

| 检查 | 状态 | 结果 |
| --- | --- | --- |
| 独立宿主占用端口设置锁 | pass | Start 耗时 3,005 ms，返回 `TargetLockTimeout { timeout_ms: 3000 }`。设置未写入，HOME 仍空，未进入启动准备且槽无 Owner。Cargo 退出 0。 |
| 宿主退出及清理 | pass | 锁宿主 PID 118596 跳过 Drop 以 77 退出，可立即重取锁且锁文件无元数据。复核宿主 PID 和测试根均已消失。 |
| 首次空 HOME Status | fail（沿用 r11） | 3,188 ms 返回 `Err(Unreachable)`，Cargo 退出 101。首个失败断言 `bound empty HOME did not prove idle: Err(Unreachable)`。底层首错 `OpenProcess` 查询 `node.exe` PID 20144 时返回 Win32 5。 |

[Cargo 命令及原始输出](cargo-test.log) SHA-256 `a1642fe82fc83d941f536d432aa4146ac717fc35ac90bde3d034ef611e2ef685`。

[空 HOME 原始证据和共享接口缺口](../team88-20261129-r11/result.md)。本轮覆盖独立宿主持锁阶段。GUI／CLI 同锁复验至创建、子进程创建后的记录空窗、新安装器与普通桌面验收仍待验证。
