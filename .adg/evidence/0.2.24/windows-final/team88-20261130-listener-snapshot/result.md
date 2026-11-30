# TEAM88 Windows 已验真监听快照

状态为 accepted:false。源码 62d6eda3c225d95a372ca9db90acbc718ca8fe2c，单文件净差。原始输出见 product-stdout.txt、product-stderr.txt，命令和编译元数据见 product-run.json。

- 待证伪判断为服务记录未经共享读回时，原生观察可能提前保存监听快照，后续退出验证可能引用尚未确认的快照。现在常规观察通过记录及期限复核后才保存快照。Stop 使用最后一次通过活体验证的快照，并在共享 Stop 请求获确认后保存。
- 产品 MSVC 定向回归退出 0，13 通过、9 忽略、0 失败，测试阶段 7.27 秒，全程 91.535 秒。无失败断言。预期拒绝覆盖 PID-only、访问拒绝、IPv4/IPv6 未知监听、端口锁竞争和已过期窗口。日志中的 Win32 5 为访问拒绝夹具的预期原始结果。
- 两个具名夹具目录及其 PID 复查缺席。锁宿主退出 77，测试已重新取得同一把锁。挂起的访问拒绝夹具按测试设计以 242 强制退出，Job 活跃数为零。见 cleanup.json。两个已有 schema 摘要与编译前一致。
- 固定官方 2.99.0 的面板和自动重启沿用 b72384a9bd5110467932f58cdcd8f9c4ad6c2f8a。正常退出与退出 75 的原生登记读回沿用 d4212df84615929b08f88b19760a25520ac6efe8。

## 待接入的共享接口

本轮在同一特性分支重新核对 d59636a240b8e8994a8b17d90574c60f2c2c5604 的交接。共享 Status context 与 PortSettingsGuard::lock_for_start 已在 0d6f5ac29a47b72bd0df8d762385834f5544677e。

| 负责人 | 入口 | 所需交付 |
| --- | --- | --- |
| Mac／共享启动 | data_root/startup_v2.rs::resolve_with_install | 在可信首次创建最终绑定 HOME 的事务中接原生登记。既有 HOME 缺登记继续拒绝。 |
| Mac／共享端口 | runtime/port.rs::StartPortPlan::commit | 在原 guard 下恢复缺席或既有文件的精确前像和 revision，覆盖写后读回失败及创建前超时。 |
| Mac／共享 CLI 与 IPC | terminal_cli.rs::forward、forwarding_command 及 IPC 分发 | 创建或替换实例的正常入口转交同一生命周期和每 HOME 锁，或在创建前拒绝。当前 Windows forwarding_command 仍直接调 Node。 |

普通桌面批次待上述接口交付。首次可信空闲、GUI／PATH ocx 并发至多创建一次、端口回退、中断未知与正常 30／5／10 秒启停均未验收。保留普通账户原失败及跨账户 Node 对照。
