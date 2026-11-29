# TEAM88 固定运行包启动拒绝定向回执

accepted:false

源码提交 36a5d8ad263d31068772879a991e2a6c87fd5fda 位于 codex/024-windows-team86-native。本轮待证伪判断为固定官方 2.99.0 运行包就绪后，仅有 PID 或端口设置锁被占用时，当前原生 Start 在 30 秒内拒绝，而且未到达创建进程的边界。

| 检查 | 结果 | 首错或实测 |
| --- | --- | --- |
| 全新已绑定 HOME 在 5 秒内证明空闲 | fail，复用原件 | 2,104 ms，Cargo 101。首个断言为 bound empty HOME did not prove idle: Err(Unreachable)。首个原生失败为 require_images_idle 打开 session 1 的 node.exe PID 20144 时返回 Win32 5。缺少可信镜像路径和文件身份，仍返回未知。 |
| PID-only 的 Start | pass | 2 ms，返回 windows024_owner_unknown，原 ocx.pid 字节保持一致。 |
| 端口设置锁被占用时的 Start | pass | 3,001 ms，返回 TargetLockTimeout { timeout_ms: 3000 }，原 guard 仍持锁。 |
| 两项拒绝的副作用 | pass | 端口设置文件仍缺席，HOME 文件集合不变，无启动日志目录、Owner 或启动回执，直接子进程与相关双栈 TCP 监听的前后快照无新增。两项均未到达创建进程前必经的启动准备边界。 |
| 未知监听和已耗尽预算 | 原生 Status 回归已通过 | 见 [上一轮定向证据](managed-home-idle-native.md)。接入共用 Start 后的等价实测待办。 |
| 全新 HOME 的生产 Status、共用 Start 和双宿主并发 | blocked | OfficialStatusSource::fetch_inner_at 缺将实际 Desktop 根、可重复读取的 mutation gate、原 deadline 传入 status_with_context 的接线。modules::runtime::port::prepare_start 缺调用方持同一设置 guard 时的只读选端口和复验后写入接口，还需持锁至创建边界及跨宿主可读的启动事实。见 [共享接口交接](shared-interface-handoff.md)。 |
| 同源 CI、安装器和普通账户实机验收 | blocked | 共享分支为 d4d5c07a56b7610e0de0ecde907d2f09a2680114，main 仍为已作废候选的 9a452c37d3005119042d81ee1ae8f62c4920c4d0，未有包含此回归的同源 MSI／NSIS。 |

实际命令和退出码如下。执行身份为 15119、session 2、管理员角色未启用。此轮属于原生定向实测，普通账户 marenben 桌面验收待新候选。执行前加载了 test/windows024-native/msvc-env.ps1。

    cargo +stable-x86_64-pc-windows-msvc test --locked --manifest-path apps/desktop/tauri/Cargo.toml --target x86_64-pc-windows-msvc --lib team88_pinned_runtime_start_denials_have_no_launch_side_effects -- --ignored --nocapture --test-threads=1

Cargo 退出 0，1 通过、0 失败，测试含两次解包共 144.86 秒。两案各自使用新隔离目录，已核对 Desktop 绑定。只读复用固定运行归档，清单 SHA-256 为 42539a22dde96977d7575077d3e27e4537fe2794a46c07c565a73cedb7a11a1a，归档 SHA-256 为 14ef6025a9554e9b37ae2bce0c32d6206a4f82ccacb3d07ade20d5e3adaacba7。旧候选程序未启动。

[本轮原日志](pinned-runtime-start-denials-msvc-r1.log) 的 SHA-256 为 38d7e3c6f8593d313bc64637e982f291b12095ad06d6d964677aebd10a20794e。失败原件见 [空 HOME r4 日志](bound-empty-home-msvc-native-idle-r4.log)。本轮 fixture.close() 成功，复核 ocxd024-team88-start-denials-JnURil 已不存在。marenben 和历史证据保留。
