# TEAM88 终端绑定回执 · 2026-12-01

源码 feature/024-team86-shared@ec71fa48074b62bc91f2407a92eebe7bb9fbfd20，accepted:false。

| 接口 | 已实现行为 |
| --- | --- |
| startup_v2::resolve_with_install → prepare_home | ad6a6d8a8 首次创建 Windows 内部 HOME 时持锁登记 Fresh。既有 HOME 缺登记或留有 Pending 时保留原状。 |
| terminal_cli::selected_binding | 设置页、转发与上下文校验共用启动时发布的位置。Windows 显式沙箱内校验 profile、安装根、数据目录与 HOME 的边界，位置缺失时拒绝。沙箱禁止写真实 Windows 用户 PATH。 |
| GUI／终端启停 | 7833fcbdc 校验 PATH 入口登记后将受支持的启停交给 Desktop，共用 HOME 生命周期锁。已核对的只读命令沿用原包。 |
| StartPortPreimage::restore | 0f9ca5f76 确认未创建时，在原锁内恢复端口文件原字节（含 revision）或原缺席状态，再读回核验。 |

macOS 在 apps/desktop/tauri 执行以下命令。

| 命令 | 结果 | 日志 |
| --- | --- | --- |
| cargo test --lib terminal_cli | 23 通过，2 个要求显式二进制的测试默认忽略 | [bind.log](bind.log) |
| cargo test --lib startup_v2 | 9 通过 | [startup.log](startup.log) |
| cargo test --lib modules::runtime::port::tests | 8 通过 | [port.log](port.log) |
| cargo clippy --lib --tests -- -D warnings | 通过 | [clippy.log](clippy.log) |
| cargo xwin check --tests --target x86_64-pc-windows-msvc | 交叉检查通过 | [xwin.log](xwin.log) |

Windows 开发账户在 7833fcbdc 上测得 Fresh 3004 ms 允许启动，Pending 2933 ms 未知并禁启。PID-only、缺登记及争锁拒绝，IPC 49/49、固定包命令 9/9 的明细见[原始回执](https://github.com/gzers/opencodex-desktop/blob/edafe1a718875614046699b0f1ce9b11671d0fd5/.adg/evidence/0.2.24/windows-final/team88-20261201-home-scope/result.md)。官方 2.99.0 面板／自动重启退出码 75 复用回执 0045b6537，创建失败回退与中断复用 64a9de3af。

Windows 从本次源码构建真实 Desktop。先验证显式沙箱绑定。真实 PATH 登记及并发使用专用可销毁普通账户的正常模式，保留其他账户的 Node。先在可信新 HOME 测首次 Status（5 秒内允许启动），再测未完成登记（5 秒内显示未知且禁启）。在确认空闲的独立夹具上，从 GUI 与已登记 PATH ocx 并发 Start，记录真实创建次数（至多一次）、PID、端口与正常 Start／Status／Stop 的 30／5／10 秒结果。记录账户 PATH 还原和夹具清理结果，失败单独保留。Doctor、受控下载及候选另行验收。
