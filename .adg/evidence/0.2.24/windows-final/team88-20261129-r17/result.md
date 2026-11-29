# TEAM88 Windows：挂起进程在创建时加入 Job

`accepted:false`

待证伪判断：Windows 能在 CreateProcessW 返回前将挂起进程加入原生 Job，同时保留受限标准句柄继承。用原生句柄直接核验成员，恢复后检查退出码、实际 SID、Job 清空和目录清理。

代码分支 `codex/024-windows-team86-native`，提交 `37d1cb2ff9cb4a5496d15dd1eaf4012f2490b3e9`。MSVC 测试同时包含两份尚未提交的接线（与 r16 相同）。三个 Windows 文件的 Git blob：

| 文件 | Blob |
| --- | --- |
| windows_official_runtime024/process.rs | `43e74f51960dd623308c38af49a09bd83bd74f4e` |
| windows_official_lifecycle024.rs | `e7ea1c9623227ab6e5300bfedbbfedc38165c0cd` |
| windows_official_lifecycle024_tests.rs | `124ba32c5f51efcba961c129887de598dfc0d729` |

| 检查 | 状态 | 实测 |
| --- | --- | --- |
| 挂起创建时已加入 Job | pass | PID 108016 恢复前已在 Job，stdout 长度为零。恢复后退出 0，stdout 中 SID 与原句柄令牌一致，Job 清空。 |
| MSVC TEAM88 定向 | pass | Cargo 退出 0，8 通过，5 跳过。独立宿主 PID 92628 持锁时 Start 在 3,001 ms 拒绝，锁宿主退出 77 后可重新取锁。 |
| 普通账户绑定空 HOME | fail（复用 r16） | 3,007 ms 返回 `Err(Unreachable)`。首断言 `bound empty HOME did not prove idle: Err(Unreachable)`。扫描 session 1 的 node.exe PID 20144 得 Win32 5。 |
| 生产 GUI／CLI 并发与异常退出 | blocked | 已覆盖挂起创建到入 Job 的空窗。匿名 Job 没有 kill-on-close，宿主退出后仍缺每 HOME 持久意图及后继可核验的启动事实或整树退出证明。共享交接 `b52db3c2ae275000db38ba07ad6b20554d4dcc77`。 |
| 新候选普通桌面全轮 | blocked | main 仍为作废的 `9a452c37d3005119042d81ee1ae8f62c4920c4d0`，没有可验收的同一 main SHA 双平台绿色 CI 和 MSI／NSIS。 |

首轮夹具在入 Job 后恢复，cmd 内建命令退出 1，首断言期望退出 0，Cargo 退出 101。仅清理本轮夹具，Job 成员降为零。二轮原位 cmd.exe 被现有文件校验拒绝（`reparse, multiple-link or wrong-kind object`），Cargo 退出 101，原日志见下。最终改用复制到私有夹具目录的 whoami.exe，保留生产参数编码与文件校验。

复核 PID 108016、92628、120060、88876 均无查询结果。`C:/Users/15119/ocxd024-team88-job-eHZYGV` 和 `C:/Users/15119/ocxd024-team88-port-lock-host-v4EXVW` 均已删除。历史失败证据保留。全部证据沿用原 Start／Status／Stop 30／5／10 秒预算。W2、双 SID 和发布暂停。

- [最终 Cargo 原始日志](msvc-team88.log)，SHA-256 `bd84acf512ba0574e356b5c089b26e3fcea98b7da36c52eccdd570d742e377be`。
- [第二次夹具失败原始日志](msvc-cmd-fixture-failed.log)，SHA-256 `95502a962fc12874e3d49e6408f3af1cbfb1deaa3df2a902b84b8991175f43fc`。
- [最终执行命令](commands.ps1.txt)。
- [r16 生产 Status 首错与跨宿主争锁](../team88-20261129-r16/result.md)。
