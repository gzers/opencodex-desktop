# TEAM88 Windows r19：同一个宿主持锁时的两条启动路径

`accepted:false`。

待证伪判断：独立宿主持有同一端口设置锁时，保存和显式端口两条 Start 路径均在锁等待上限内拒绝，且不会进入启动准备；宿主正常退出后锁可重新获取。

源码 `codex/024-windows-team86-native@2fa74179216d4adae617b518572fd15cd60ce361`。实测为 Windows x64 MSVC、15119 Medium 令牌、RDP session 2。此轮运行原生测试，不运行作废候选。Start／Status／Stop 预算仍为 30／5／10 秒。

| 项目 | 状态 | 实测 |
| --- | --- | --- |
| 保存端口 Start | pass（定向） | 独立宿主 PID 119636 持锁，command wrapper 3,005 ms 返回 `TargetLockTimeout { timeout_ms: 3000 }`。 |
| 显式端口 Start | pass（定向） | 同一宿主持锁，原生 `execute(Some(49152))` 3,001 ms 返回同一锁错误。 |
| 拒绝副作用 | pass（定向） | 两次均未写设置文件、未进入启动准备、HOME 仍为空、未留下 Owner。进程与双栈监听的直接观测复用 r18 固定包证据。 |
| 新绑定 HOME 首次 Status | fail（复用 r16） | 3,007 ms 返回 `Err(Unreachable)`，Cargo 退出 101。首个失败断言 `bound empty HOME did not prove idle: Err(Unreachable)`。`process.rs::require_images_idle` 读取另一会话的 `node.exe` PID 20144 时收到 Win32 5。相同前提未重跑。 |
| 两宿主同时启动，最多创建一次 | blocked | r19 证明争锁时第二入口拒绝。持久登记、可创建入口覆盖及后继对原 broker／Job 的可信接续待交付。详见 [Windows 交接](../team88-shared-20261129/windows-receive.md)。 |
| 同源 CI、MSI／NSIS、marenben 新 HOME | blocked | fetch 的 `main` 仍为作废的 `9a452c37d3005119042d81ee1ae8f62c4920c4d0`。[Actions 46243947734](https://github.com/gzers/opencodex-desktop/actions/runs/46243947734) 对应共享分支 `1fb1a9180e517a1f2868cf8f550d67a3f8adc68b`，未包含 Windows 后继；没有可验收的新安装器和摘要。 |

初版 Cargo 退出 0，但两次调用都经保存端口 wrapper，`Some(49152)` 未覆盖原生显式端口入口。初版原始文件保留，不作为显式端口证据。修正后同一命令退出 0，1 项通过，无失败断言。准确命令见两份原始 Cargo 日志首行。

两轮锁宿主 PID 105192 和 119636 均由测试正常退出，退出码 77。两轮均重新取得目标锁并移除本轮夹具，随后复查两个 PID、两个夹具目录均缺席。保留原始失败证据以及普通账户和 Profile。W2、双 SID 和发布继续暂停。

- [初版原始日志](initial/cargo.log)及[退出码](initial/exit-code.txt)
- [修正版原始日志](corrected/cargo.log)及[退出码](corrected/exit-code.txt)
- [原始文件 SHA-256](sha256.txt)
- [r18 固定包拒绝证据](../team88-20261129-r18/result.md
