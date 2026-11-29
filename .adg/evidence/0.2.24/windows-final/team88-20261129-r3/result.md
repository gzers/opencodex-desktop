# TEAM88 同名进程的原生空闲判定回归

accepted:false

源码 490afaca4f92e4f498f77a7b74eae528ac97f301。Windows 15119 会话，在当前 Profile 内创建独立测试夹具，调用产品原生进程观察函数。待证伪判断是匹配文件名的进程只有在其镜像可核验且位于程序根外、文件身份不同的情况下才可被排除。

加载 test/windows024-native/msvc-env.ps1 后运行：

    cargo.exe +stable-x86_64-pc-windows-msvc test --locked --offline --manifest-path test/windows024-native/Cargo.toml --target x86_64-pc-windows-msvc --test process team88_same_name_requires_verified_outside_image_to_exclude_process -- --exact --nocapture

| 测项 | 状态 | 实测 |
| --- | --- | --- |
| 程序根外的同名独立副本 | pass | PID 119568 挂起，28.9661 ms 返回空闲，两次观察均确认进程存活且没有入口执行标记。 |
| 程序根内的同名独立副本 | pass | PID 121276 挂起，28.5835 ms 返回 PermissionDenied，原文 active or ambiguous selected runtime process；无入口执行标记。 |
| 夹具清理 | pass | 两个最终夹具进程恢复后均正常退出，退出码 0，目录在测试内确认去除。外部读回复核原始失败轮 PID 121956 和最终轮两个 PID 均已消失。 |

最终定向测试退出码 0，1 项通过。首次草稿轮使用同名副本和硬链接，退出码 101。首错是第二个夹具在启动时被拒绝，原文 reparse, multiple-link or wrong-kind object，发生在扫描硬链接前。首轮普通副本确认耗时 24.315 ms。最终用例改用同名独立副本验证程序根边界。首次草稿原始 stdout 和 stderr 一并保留，失败轮夹具目录复核无残留。

本轮测到的是 Windows 原生进程观察边界。已绑定空 HOME 的产品实测仍沿用 9e3cfb5597c13b25cbc12e79b9bfd1a258cb7d14。异宿主挂起证据沿用 f447b0cfc48961649c50364e73d13391005c4375。产品 Status 上下文和 GUI／CLI 同锁启动验收待共享接口联调。

原始日志 SHA-256

- same-name.stderr.log 4604d3a73a18d79ce79b183343bba7859f648bac3553fbc8cb7b169b15195932
- same-name.stdout.log 404241e713e369ecb2405d56e99e7867f852d1683cc8a8b5d4b8c80c75b11e6b
- verified-outside-image.stderr.log 40c3e0ef8bc5771c7427f1fdf1ed192d8e6b7df9c7675fa32058e3102b29ad57
- verified-outside-image.stdout.log bafb0a51469d0e38b722d740cc3882dca597e2d2726a60a78156b4a62604375f
