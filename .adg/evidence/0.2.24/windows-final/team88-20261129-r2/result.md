# TEAM88 双宿主挂起镜像定向回归

accepted:false

源码 bccf9baaaf14efae94ec4be3a79a6235af2e15dc。Windows 15119 会话，两个独立测试宿主和 Profile 内新夹具。空 HOME 实测沿用 9e3cfb5597c13b25cbc12e79b9bfd1a258cb7d14，单宿主挂起回归沿用 cbb643d6d1b646fc84414662974eb5553e15b7a5。

待证伪判断是首宿主异常退出前后，已创建且未恢复的受管镜像即使没有用户代码执行标记或 TCP 监听，第二宿主也会在 5 秒内拒绝认定空闲。

加载 test/windows024-native/msvc-env.ps1 后运行：

    cargo.exe +stable-x86_64-pc-windows-msvc test --locked --offline --manifest-path test/windows024-native/Cargo.toml --target x86_64-pc-windows-msvc --test process team88_suspended_image_blocks_idle_after_abrupt_host_exit -- --exact --nocapture

| 测项 | 结果 | 原始观察 |
| --- | --- | --- |
| 测试宿主仍在，子进程挂起 | pass | PID 119868，创建 FILETIME 134403869726864974，38.9013 ms 返回 PermissionDenied，active or ambiguous selected runtime process。 |
| 首宿主异常退出 | pass | 宿主 PID 111804 退出码 1，原挂起子进程句柄仍未发出退出信号。 |
| 第二宿主从原生镜像表复查 | pass | 35.7711 ms 返回同一明确的镜像拒绝。前后均无子进程用户代码执行标记、IPv4 或 IPv6 TCP 监听。 |
| 强制清理测试子进程 | pass | 按 PID 和创建时间核验后仅使用已保留的夹具进程句柄强制退出，再次确认选定镜像空闲。两 PID 均已消失，Profile 夹具目录已删除。 |
| 生产 GUI／CLI 同锁复验及最多一次创建 | blocked | 仍需共享 Status 的绑定上下文和同一端口锁下的准备及提交接口。本次原生夹具验证了异宿主镜像拒绝，未调用生产启动入口。 |

Cargo 退出码 0，1 项通过，0 项失败，无失败断言。测试夹具强制清理不计为产品 Stop 或 Closed。本轮未复跑已作废候选。

原始日志 SHA-256：

- abrupt-host.stdout.log 47beb0870071d2e1b37dfa1fc3844effaa7646f4bf936e9a387301803e068717
- abrupt-host.stderr.log 5794fcbf9cb3a4f8aaa8727d5b69e6d0363836a8d5e37178ed21f05a0c3215f1
