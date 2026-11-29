# TEAM88 已绑定空 HOME 的 Status 定向复测

accepted:false

源码 b6c8f99b53aaec9ebd8c89bc79cf3ecfa06c36dc。运行账户 15119，非提升令牌，session 2。使用固定官方 2.99 运行包作为夹具输入。

待证伪判断为全新、已绑定的隔离 HOME 能在 5 秒内返回可信空闲并使 can_start=true。

    cargo +stable-x86_64-pc-windows-msvc test --manifest-path apps/desktop/tauri/Cargo.toml --locked --offline --target x86_64-pc-windows-msvc --lib infrastructure::windows_official_lifecycle024::tests::team88_bound_empty_home_status_can_start_within_five_seconds -- --exact --ignored --nocapture

MSVC 编译成功。首次 Status 用时 3,179 ms，返回 Err(Unreachable)，can_start=false。Cargo 退出 101。

- 首个失败断言为 bound empty HOME did not prove idle: Err(Unreachable)。
- 首个底层错误为 require_images_idle 查询 node.exe PID 20144 时 OpenProcess 返回 Win32 5。
- 同轮只读权限探针记录如下，PID 位于 session 1，镜像身份未知。仅凭会话或文件名无法排除该进程。探针不构成验收放行证据。

| OpenProcess 掩码 | 结果 |
| --- | --- |
| 0x1000（QUERY_LIMITED_INFORMATION） | Win32 5 |
| 0x100000（SYNCHRONIZE） | Win32 5 |
| 0x101000（前两项组合） | Win32 5 |

夹具目录 C:/Users/15119/ocxd024-team88-idle-LBHtNL 由用例删除，随后 Test-Path 为 False。拒绝回归复用 [原始证据](../team88-20261129-r5/result.md)。普通桌面候选实测、共享 Status 和同锁 Start 联调待完成。

[原始日志](team88-bound-empty-home-msvc-20261129T0141429244711Z.log) SHA-256 e4a8cf522d1a5acc1447f243272808cbbbd310976d1f5c647fa51d4f05c61fbe7。