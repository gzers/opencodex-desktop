# TEAM88 Windows 原生「确证未创建」回执

2026-11-30。源码 196432be08a839d90be2219b7d1f1ce0e096af3e，目标分支 feature/024-team86-shared。TEAM88 交接 658272d770381300c100a3282b85e2dd27efda9e、补充 510c5bc4f11295126a2a313bcfbfa6885ef80024。accepted:false。

本轮待证伪判断：仅凭磁盘上的 Pending 代次，或创建成功后无法核验的结果，可以误写 RolledBack。Windows 组件改为仅接受原始 PendingLaunch 产生的内存凭据。正常调用方仍须持原 PortSettingsGuard，先完成端口原存在性、字节和 revision 的精确回退及读回，再消费凭据。创建后无法核验、登记不匹配、宿主中断及端口回退未确证时仍拒绝新启动。

| 定向项 | 结果 | 最终复验 |
| --- | --- | --- |
| 原生登记与未创建回退 | pass，7 个 | 20,799 ms（含编译），退出 0。坏镜像返回原始 Win32 216，确证未创建，登记可在组件契约下进入 RolledBack(1)。 |
| Job 内挂起创建与创建后核验失败 | pass，1 个 | 217 ms，退出 0。测试夹具强制退出 241，登记仍是 Pending(1)。 |
| 退出 75 替换校验 | pass，1 个 | 387 ms，退出 0。错误 Job、活成员、双栈监听或运行记录仍在时拒绝。原 Job 达到退出条件后只保留一次 Pending(2)。替代夹具正常退出 0 后记录 Closed(2)。 |
| 宿主中断后的后继拒绝 | pass，4 个 | 322 ms，退出 0。原宿主退出 73 后保留 Pending。后继拒绝，包括原 Job 成员已退出的夹具。强制清理不记作 Stop 或 Closed。 |

首次回归退出 101，首错为测试断言只接受坏镜像 Win32 193，机器实测 Win32 216。第二、三轮覆盖两种坏镜像错误，继续断言原始错误、无创建凭据类型及登记回退。原始 stdout/stderr、合并日志及逐项命令见本目录三组 msvc JSON 与日志。耗时为测试命令墙钟时间，与产品 30／5／10 秒预算分别记录。

通过轮的测试夹具由用例清理。首轮失败夹具 C:\Users\15119\ocxd024-process-44092-0 与历史失败夹具 C:\Users\15119\ocxd024-process-142088-0 保留。本轮只跑原生组件，未安装新 MSI／NSIS。固定官方 2.99 面板及自动重启复用 b72384a9bd5110467932f58cdcd8f9c4ad6c2f8a 和 4a88be2f92ad6c0249cad8fa156192a78b1bb071 的原日志。

共享生产接线仍等三项 Git 回交，见相邻 team88-20261130-entry-closure/handoff.md 及 90bb2a42291fcf5019aad02c296ffa1eb9c3fc0b。

| 依赖 | 待交付 |
| --- | --- |
| modules/data_root/startup_v2.rs::resolve_with_install | 明确新绑定 HOME 最后一级由 Registration::provision_home 独占创建的权威调用点与文件写者。 |
| modules/runtime/port.rs::StartPortPlan::commit | 在原 PortSettingsGuard 内精确回退并读回原存在性、字节和 revision，覆盖提交已写但读回失败、创建前预算耗尽、确证未创建。 |
| terminal_cli.rs::{forward,forwarding_command} 与约定 IPC | 生命周期分流、可透传 argv 白名单、所有支持的创建类入口闭合及源码 SHA。 |

生产首次 Status、真实 GUI／PATH ocx 并发、端口文件精确回退、宿主中断未知拒绝及正常 Start／Status／Stop 组合均待验。收到共享接口后在 marenben 普通桌面使用全新绑定 HOME 验证，保留跨账户 Node 与旧失败现场。W2、双 SID 和发布暂停。
