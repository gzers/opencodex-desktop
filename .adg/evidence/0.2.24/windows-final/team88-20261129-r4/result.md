# TEAM88 已绑定 HOME 的 PID-only 拒绝回归

accepted:false

代码 4c3b93a682875de46e1ee9aee140c247d07f67a0。调用账户 15119，session 2。在真实 Profile 下创建全新任务目录，初始化绑定的 Desktop 根，HOME 仅放置 ocx.pid。待证伪判断为 PID 记录单独存在时，原生 Status 无法证明空闲，当前 Start 入口在选端口及准备程序之前拒绝。夹具使用缺失的启动入口，只覆盖拒绝阶段。

加载 test/windows024-native/msvc-env.ps1 后运行：

    cargo.exe +stable-x86_64-pc-windows-msvc test --locked --offline --manifest-path apps/desktop/tauri/Cargo.toml --target x86_64-pc-windows-msvc --lib team88_bound_home_pid_only_blocks_idle_and_start -- --nocapture

| 测项 | 结果 | 实测 |
| --- | --- | --- |
| 原生 PID-only Status | pass | 12.5197 ms，Unreachable，未登记 Owner slot。 |
| 当前 PID-only Start | pass | 1.8069 ms，windows024_owner_unknown，无成功回执。ocx.pid 内容保持，HOME 无额外记录，未创建设置或设置锁，slot 未保留 Owner。 |
| PID-only 夹具清理 | pass | 测试中删除，运行后枚举 Profile 无本轮目录。 |
| 全新已绑定空 HOME | fail，复用原轮 | 引用 9e3cfb5597c13b25cbc12e79b9bfd1a258cb7d14 的 bound-empty-home-msvc-native-idle-r4.log。Cargo 101，2104 ms，can_start=false。首断言 bound empty HOME did not prove idle: Err(Unreachable)。 |
| GUI／CLI 同锁、生产进程和监听读回 | blocked | 等待绑定 Status 上下文及调用方持设置锁的端口准备接口。 |

本轮 Cargo 退出 0，1 项通过。正式普通账户桌面验收沿用同源候选前提。

空 HOME 的原生首错在 require_images_idle 的 OpenProcess(node.exe, 20144)。本次接续的只读权限对照中，同一目标在当前调用令牌下分别请求 0x1000、0x100000、0x101000，均返回 Win32 5。当前进程对照三项成功。该对照仅核验进程句柄权限，未获得目标镜像身份，空 HOME 用例沿用原结果。未对目标进程执行变更。

具体接线见 9e3cfb5597c13b25cbc12e79b9bfd1a258cb7d14 的 shared-interface-handoff.md。OfficialStatusSource::fetch_inner_at 需要向 status_with_context 提供实际绑定的 Desktop data root、可重复读的 mutation gate 和原截止时间。port::prepare_start 需要接收调用方持有的同一 TargetFileLock，供 Start 同锁复验、端口准备及创建边界使用。

原始日志 SHA-256
- bound-pid-only-msvc-r1.stdout.log 64373f91b61e5b067d57858be67599367587dcfd24ac05572ac6d4f5d2072f07
- bound-pid-only-msvc-r1.stderr.log f48965edf0bb8b4afe2026427ed3d09a5b4deadd7add7b4c6cee5a7e737fe45e
