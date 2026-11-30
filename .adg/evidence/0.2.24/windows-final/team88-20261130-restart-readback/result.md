# TEAM88 Windows 监督重启退出读回

2026-11-30，accepted:false。

源码 402dc0d0e4c71cce01be88df5d84c8488898b6d6，合同 658272d770381300c100a3282b85e2dd27efda9e，IPC 写集 510c5bc4f11295126a2a313bcfbfa6885ef80024。

待证伪判断为原进程退出 75 即可授权替换，或者旧代次仍能通过读回。

| 项目 | 状态 | 实测 |
| --- | --- | --- |
| 原 Job、退出 75、双栈监听和官方运行记录 | pass | MSVC 命令退出 0，总耗时 4,053 ms，含编译。测试本体 190 ms。活跃成员、IPv6 监听冲突、截止时间耗尽、错代次及任一官方记录残留均拒绝。完整读回和后继打开均保留 Pending(1)。 |
| 正常退出后登记与后继读回 | pass | MSVC 命令退出 0，总耗时 283 ms。原 Job 清空、退出 0、双栈监听和两份官方记录缺席后，17.3958 ms 写 Closed(1)，后继 41.1218 ms 读回。 |
| 固定官方 2.99.0 重启 | pass / blocked | 复用 b72384a9bd5110467932f58cdcd8f9c4ad6c2f8a。Python → Node → Bun，面板重启 2,296 ms、自动重启 8,344 ms。受监督退出 75，未监督 detached 替代仍在原 Job。直接父进程退出后 Bun 自然退出 0，父进程消失后的触发仍 blocked。历史首错 panel request returned None，换隔离端口后通过。 |
| 普通桌面首次 Status、GUI／PATH ocx 并发、端口精确回退、中断拒绝及正常启停 | blocked | 共享首次 HOME 登记、持锁端口精确回退和 CLI／IPC 接线待交付。接口请求 d59636a240b8e8994a8b17d90574c60f2c2c5604。既有普通桌面首拒绝见 a2a37fe0896c601bdeb798b22b1fa92d3c12ddc6，2,413 ms 返回 Unreachable／can_start=false，OpenProcess 跨账户 Node 返回 Win32 5。 |

本轮两项定向测试首错均为 null。run.json 保存原命令、退出码和总耗时。原始 stdout、stderr 保留。cleanup.json 核对两个 Profile 下的测试目录已移除、六个观察 PID 与三个监听端口均无残留。未做强制清理。保留旧失败现场及 marenben 账户与 Profile。Start／Status／Stop 预算 30／5／10 秒。暂停 W2、双 SID 和发布。
