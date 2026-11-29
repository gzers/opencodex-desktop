# TEAM88 挂起运行镜像定向回归

accepted:false

源码 323a5f9f833b839e13132fe8aabde8538e1adb9b。Windows 15119 会话中的独立原生夹具，目录位于该用户 Profile，使用测试专用镜像。前次空 HOME、端口竞争及诊断证据沿用 9e3cfb5597c13b25cbc12e79b9bfd1a258cb7d14。

待证伪判断为选定镜像已创建但尚未执行用户代码、没有启动记录或监听时，原生镜像检查仍会在 5 秒内拒绝空闲。

加载 test/windows024-native/msvc-env.ps1 后运行：

    cargo.exe +stable-x86_64-pc-windows-msvc test --locked --offline --manifest-path test/windows024-native/Cargo.toml --target x86_64-pc-windows-msvc --test process team88_selected_image_blocks_idle_before_resume -- --exact --nocapture

| 测项 | 结果 | 观察 |
| --- | --- | --- |
| 创建前的专用镜像 | pass | 原生镜像检查确认空闲。 |
| 选定镜像已创建、仍挂起 | pass | PID 117264 可见，无用户代码标记，双栈 TCP 表无该 PID 的监听。31.2932 ms 返回预期拒绝 active or ambiguous selected runtime process。 |
| 夹具正常退出和清理 | pass | 夹具退出码 0，重新确认空闲。随后复核 PID 117264 不存在、夹具目录已删除。 |
| 生产 GUI／CLI 同锁复验、双宿主并发与异常退出 | blocked | 仍依赖已交接的端口事务与跨宿主启动事实。本次只验证原生镜像检查。 |

Cargo 退出码 0，1 项通过，0 项失败。无失败断言。未复跑旧候选，未完成生产安装器验收。

原始日志 SHA-256：

- suspended-selected-image.stdout.log da46fc045e7988af4c55f6d8b24d55a92ecc24316313f9580eb4956a2f40231d
- suspended-selected-image.stderr.log 7434c146ed98c75d09edf1e711ba5d86a55f6b02b3d9b078f4b914505b3c8299
