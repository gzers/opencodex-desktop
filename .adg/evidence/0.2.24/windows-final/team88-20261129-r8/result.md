# TEAM88 Windows 镜像访问被拒时的生产 Start 回归

accepted:false

源码 `33807d3b04758615a81eaea050a955e310b50d9c`，生产基线 `86eb5aaee7085f8ad7f3721841382fdc1ba7203a`。待证伪判断为真实镜像查询返回 Win32 5 时，生产 Start 在写端口或创建进程前拒绝。测试经 `commands::windows_lifecycle024::execute` 调用 Windows 生产 Start。固定运行资源来自预置的官方 2.99 运行包，未运行作废的 9a452c37d 管理器。

```powershell
. test/windows024-native/msvc-env.ps1 -RustRoot 'D:/Users/15119/WorkSpace/Code/tools/opencodex-desktop/.toolchain' -Tools 'D:/Users/15119/WorkSpace/Code/tools/opencodex-desktop/.toolchain/msvc-w1c/msvc'
$env:CARGO_TARGET_DIR = 'C:/Users/15119/.codex/worktrees/team82-windows-ci/ci-evidence/desktop-target'
$env:OCXD024_NATIVE_INPUT = 'C:/Users/Public/ocx-team85-9a452c37d-r1/program/runtime-bundle'
cargo +stable-x86_64-pc-windows-msvc test --manifest-path apps/desktop/tauri/Cargo.toml --locked --offline --target x86_64-pc-windows-msvc --lib infrastructure::windows_official_lifecycle024::tests::team88_pinned_runtime_start_rejects_unqueryable_image_before_port_write -- --exact --ignored --nocapture
```

| 场景 | 状态 | 实测 |
| --- | --- | --- |
| MSVC 测试构建 | pass | 1 分 47 秒。 |
| 真实镜像访问拒绝夹具 | pass | 已持有独立挂起 node.exe（PID 122304）。对夹具进程重新调用 OpenProcess 返回 Win32 5。 |
| 生产 Start 拒绝无端口副作用 | fail | 3,286 ms 返回 windows024_owner_unknown。端口设置与锁文件均出现。首个失败断言为 `image-query-denied: Start wrote port settings`。 |
| 子进程、监听和启动日志观察 | pass | 差集为空。夹具使用不同工作目录保留生产 Profile 检查作为第二道屏障，故本行仅说明本次观测。 |
| 清理 | pass | 经原 Job 强制清理夹具子进程，退出码 242，活动进程 0。独立只读查询确认 PID 不存在。失败目录 `C:/Users/15119/ocxd024-team88-start-denials-hvz3xc` 及已写端口设置保留。此清理不作为正常 Stop 或 Closed。 |

Cargo 退出 **101**。原始日志 SHA-256 为 `a23c5c27cdb4500d046a8c4b8420a2128dcb2f663cf623c7510b134924e47c48`。运行包 manifest SHA-256 为 `42539a22dde96977d7575077d3e27e4537fe2794a46c07c565a73cedb7a11a1a`。[原始日志](team88-start-image-denied-20261129T0210310487227Z.log)

复用[空 HOME 实测](../team88-20261129-r6/result.md)和[独立宿主回归](../team88-20261129-r7/result.md)。本地 `execute_async` 在新建 Owner 前调用共享 `port::prepare_start`，该函数没有接收调用方已持 guard 的入口。复验须在同一锁内覆盖端口保存与进程创建，单独在 `prepare_start` 外加前置检查仍有并发空窗。`OfficialStatusSource::fetch_inner_at` 仍缺绑定 Desktop 根和可重复读取的 mutation gate。两个接口沿用[现有交接](../team88-20261128-r1/shared-interface-handoff.md)。本轮未生成新候选。
