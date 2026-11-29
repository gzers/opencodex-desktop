# TEAM88 Windows 未知监听和过期 Start 定向回执

accepted:false

源码 aaffc93465416bb6b06011aa8f3321d58a2a6136。用 15119 的 session 2 跑 MSVC 原生入口。待证伪判断为已经由未知进程监听的自动端口在拒绝时仍保持原设置，且 Start 预算耗尽后不会进入端口或启动准备。

| 检查 | 结果 | 首错或实测 |
| --- | --- | --- |
| 首跑真实 IPv4 环回监听 | fail | Cargo 101。首个断言为 `127.0.0.1: Start rewrote port settings`。自动端口由 51058 改成 51059，并创建设置锁。10 ms 时因测试入口文件缺失退出。IPv6 断言尚未执行。 |
| 修复后真实 IPv4 和 IPv6 环回监听 | pass | 两案均 1 ms 返回 `windows024_unowned_listener`。设置字节和监听快照一致，未创建设置锁、启动日志或 HOME 记录。 |
| 已过截止的 Start | pass | 使用过期 ActionWindow 的原生入口返回 Timeout。250 ms 包含夹具等待。无端口设置、启动日志、HOME 记录或 Owner 槽。 |
| 仅有 PID 与设置锁被占用 | pass，复用固定包实测 | 分别 2 ms 和 3,001 ms。端口设置、HOME、直接子进程、双栈监听、Owner 和启动回执无变化。当前轻量回归还覆盖了 PID-only Start 与真实锁竞争的 Status。见 [固定包回执](pinned-runtime-start-denials.md)。 |
| 全新已绑定 HOME | fail，复用原始实测 | 2,104 ms，Cargo 101。首个断言为 `bound empty HOME did not prove idle: Err(Unreachable)`。`process::require_images_idle` 查询 session 1 的 `node.exe` PID 20144 返回 Win32 5，缺可信镜像路径与文件身份。`can_start=false`。 |
| 同锁下统一判定、双宿主创建与首宿主异常退出 | blocked | `OfficialStatusSource::fetch_inner_at` 缺绑定的 Desktop 根、可重复读回的 mutation gate 和原 Status deadline 的转交。`modules::runtime::port::prepare_start` 缺已持有同一 guard 时的只读选端口及复验后写入接口，含显式端口。跨宿主还需创建后、记录可见前的持久启动事实。见 [共享接口交接](shared-interface-handoff.md)。 |
| 同源双平台 CI、MSI／NSIS、普通账户桌面验收 | blocked | 等待共享接线和新 main 候选。 |

执行前加载 `test/windows024-native/msvc-env.ps1`。首跑和修复后实际命令如下。

    cargo +stable-x86_64-pc-windows-msvc test --locked --manifest-path apps/desktop/tauri/Cargo.toml --target x86_64-pc-windows-msvc --lib team88_start_refuses_unowned_listeners_before_port_preparation -- --nocapture
    cargo +stable-x86_64-pc-windows-msvc test --locked --manifest-path apps/desktop/tauri/Cargo.toml --target x86_64-pc-windows-msvc --lib team88_ -- --nocapture --test-threads=1

修复后 Cargo 退出 0。5 通过、0 失败、2 跳过，测试阶段 0.35 秒。跳过是需要固定运行包的空 HOME 及固定包拒绝用例，沿用各自原件。提交前的最终差异仅增加了格式调整，单独通过 rustfmt 检查。

复核 Profile 内无本轮夹具目录，无相关测试进程，51058、51059、56093、56094 均无人监听。保留旧失败现场、账户及日常配置。本轮未运行作废的 9a452c37d 候选、W2、双 SID 或发布。

- [首跑原日志](native-start-listener-before.log) SHA-256 `2545f76afcbf07b08ec66ffe9546c3ad95eb8189803f7b9aee7a9d8accdd3fd9`
- [修复后原日志](native-start-listener-and-timeout-msvc-r1.log) SHA-256 `636cd665911ddeaf358ffa55660b1bc31d86481118db59914c4bed6f499fdf2d`
- [清理复核](native-start-listener-cleanup.json) SHA-256 `6fdbeef46c424bb688fb49dcb01514de3bf34f816abb11e3e4b79af49c5e3513`
