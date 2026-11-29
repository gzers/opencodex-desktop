# TEAM88 Windows r18：保存和显式端口争锁回归

accepted:false

待证伪判断为 Windows 接入同一端口设置锁后，保存及显式端口仍在争锁时拒绝，只有 PID 的现场仍判为不明，三种拒绝均无启动副作用。

Windows 源码分支 codex/024-windows-team86-native，提交 3ff89af70d184cbddfe7d8766bdb5b3b58f6a2ca。测试在 15119 的 Medium 令牌、session 2，用原生 MSVC x64 和固定官方 2.99.0 运行资源执行。没有启动作废的桌面制品。运行时 manifest SHA-256 为 42539a22dde96977d7575077d3e27e4537fe2794a46c07c565a73cedb7a11a1a，完整归档为 14ef6025a9554e9b37ae2bce0c32d6206a4f82ccacb3d07ade20d5e3adaacba7。固定官方归档 official-runtime.tgz 的已知 SHA-256 为 b920ba0214a046e3c6a73447933ea467d52368d1eefb300e274394247414259c。

| 项目 | 状态 | 实测 |
| --- | --- | --- |
| 仅有 PID | pass（定向） | Start 1 ms 返回 windows024_owner_unknown。未生成设置文件或锁文件，无新增子进程、监听或启动日志。 |
| 保存端口争锁 | pass（定向） | Start 3,002 ms 返回 TargetLockTimeout { timeout_ms: 3000 }，保留已有锁文件。无设置文件、新增子进程、监听或启动日志。 |
| 显式端口争锁 | pass（定向） | Start 3,002 ms 返回同一锁错误。无设置文件、新增子进程、监听或启动日志。 |
| 新绑定 HOME 首次 Status | fail（复用 r16） | 3,007 ms 返回 Err(Unreachable)。首个失败断言为 bound empty HOME did not prove idle: Err(Unreachable)。进程扫描查询 session 1 的 node.exe PID 20144 得 Win32 5，本次只读复核该 PID 仍在同一会话。 |
| GUI／CLI 并发创建与异常退出接续 | blocked | 已覆盖争锁。生产创建需要各入口覆盖同一每 HOME 登记，且后继可认证原启动事实或整树退出。见 [Windows 交接](../team88-shared-20261129/windows-receive.md)。 |
| 同源 CI、安装器及 marenben 桌面验收 | blocked | 远端 main 仍为作废的 9a452c37d3005119042d81ee1ae8f62c4920c4d0。Actions 46243947734 的 macOS 后端成功，Windows 后端采集时仍运行。该运行使用共享 SHA 1fb1a9180e517a1f2868cf8f550d67a3f8adc68b。新主线和 MSI／NSIS 仍缺。 |

两个 Cargo 筛选的退出码均为 0，无失败断言。前置摘要检查曾误用 manifest 摘要比较 tar.gz，退出 1，错误 Pinned bundle digest mismatch，当时尚未创建夹具或运行测试。分别校验 manifest 和完整归档后执行上述回归。

两处任务夹具均已删除，匹配的测试进程数为 0。原定 30／5／10 秒预算和未知拒绝继续适用。保留 r16 等原始失败证据，W2、双 SID 和发布暂停。

- [执行命令](commands.ps1.txt)
- [保存端口和 PID 原始日志](team88_pinned_runtime_start_denials_have_no_launch_side_effects.log)
- [显式端口原始日志](team88_pinned_runtime_explicit_port_start_rejects_held_settings_lock.log)
- [退出码](exit-codes.json)、[清理回读](cleanup.txt)和[文件摘要](sha256.txt)
- [r16 首次 Status](https://github.com/gzers/opencodex-desktop/blob/169c8b97bad6e6bb9e70565878f0baa1ad000d7c/.adg/evidence/0.2.24/windows-final/team88-20261129-r16/result.md)及 [r17 独立持锁宿主和 Job](https://github.com/gzers/opencodex-desktop/blob/219d60b493297f65a63b9d07c7628ee9a2f33773/.adg/evidence/0.2.24/windows-final/team88-20261129-r17/result.md)
