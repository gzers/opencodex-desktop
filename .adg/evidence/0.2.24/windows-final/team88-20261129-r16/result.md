# TEAM88 Windows 持锁接线与首次 Status

`accepted:false`

待证伪判断：已绑定空 HOME 在原 5 秒内能够证明空闲。两个宿主使用同一端口锁时，争锁方在拒绝前不会写端口设置、进入启动或登记 Owner。

基线为共享源码 `0d6f5ac29a47b72bd0df8d762385834f5544677e`，含 Doctor 修复 `d4d5c07a5`。测试使用未提交的两个 Windows 文件，其 Git blob 分别为 `e7ea1c9623227ab6e5300bfedbbfedc38165c0cd`（生命周期）和 `124ba32c5f51efcba961c129887de598dfc0d729`（测试）。共享交接 `b52db3c2ae275000db38ba07ad6b20554d4dcc77`。

| 检查 | 状态 | 观测 |
| --- | --- | --- |
| 已绑定、全新 HOME 首次 Status | fail | 3,007 ms 返回 `Err(Unreachable)`，`can_start=false`，Cargo 退出 101。首错为 `bound empty HOME did not prove idle: Err(Unreachable)`。断言前已删除夹具。 |
| PID-only | pass | Status 约 1.68 ms 返回 `Err(Unreachable)`，Start 约 1.15 ms 返回 `windows024_owner_unknown`。拒绝用例未写设置或进入启动。 |
| 独立宿主持端口设置锁 | pass（定向） | 另一宿主的 Start 在 3,002 ms 返回 `TargetLockTimeout { timeout_ms: 3000 }`，无端口设置、新启动准备或 Owner。持锁夹具退出 77，锁可重新取得。 |
| IPv4／IPv6 未归属监听、预算耗尽、读回间锁竞争 | pass（定向） | 同次 Cargo 命令退出 0，7 通过、5 ignored，测试耗时 3.39 秒。 |
| 同 HOME 并发生产 GUI／CLI，宿主退出或取消 | blocked | 已验证争锁拒绝，生产创建到跨宿主事实可核验的窗口缺少持久边界。 |
| 新安装器、普通桌面整轮 | blocked | 等同一 main SHA 双平台 CI 成功及 MSI／NSIS 制品。 |

Windows x64 MSVC 测试运行于 15119 的 Medium RDP session 2。marenben 的 session 3 为 Disc，Administrator 的 session 1 为 Active。`native::require_images_idle` 对 session 1 的 `node.exe` PID 20144 调用 `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE)` 返回 Win32 5。生产判定保持未知拒绝。正向对照需要普通令牌可查询全部候选镜像的环境，或合同认可的独立加载镜像证据。之前的单独权限和组合探针保存在 [r11](../team88-20261129-r11/result.md)。

空 HOME 和双宿主锁夹具复核均已消失。PID 112012 无查询结果。保留 r15 和此前失败现场。只复用固定官方 2.99.0 归档字节，SHA-256 `42539a22dde96977d7575077d3e27e4537fe2794a46c07c565a73cedb7a11a1a`。

[精确执行命令](commands.txt)记录了 MSVC 初始化和进程内环境。`status-captured.json` 为工具保存的输出块，包含失败断言和退出码。

[Actions 46236913613](https://github.com/gzers/opencodex-desktop/actions/runs/46236913613) 的 frontend、release-tools、windows-smoke-evidence 已成功。backend-windows 已通过格式和 Clippy，采集时仍在运行 Windows backend regression。macOS backend job `141264866228` 退出 101，首错见 [CI 摘录](macos-doctor-ci.txt)。

共享线需要补齐的最小合同是每个 HOME 在创建边界前建立后继可读、可核验的启动意图，持端口锁跨过创建，直到后继可验证正向启动事实，或验证当前创建树已完整退出并撤销意图。异常退出后仍无法证明时，应保留意图并拒绝。当前 Windows Owner 仅在内存，端口锁随宿主退出释放，原生 Job 无 kill-on-close。仅凭锁释放和根进程状态无法证明后代完整退出。需要确认该持久事实的归属、格式及退出凭证，再实现生产两宿主验收。

进入新候选实测时沿用 Start／Status／Stop 30／5／10 秒；当前暂停 W2、双 SID 和发布。
