# TEAM88 已绑定空 HOME 的首个拒绝点

accepted:false

源码 `bc128e5ddfebfaddd877ea4cdebb830c5775d828`。待证伪判断是全新、已绑定的受管 HOME 在 5 秒内返回可信空闲并令 `can_start=true`。本次在 15119 的非提升令牌（Medium，session 2）运行独立 MSVC 测试。旧候选只提供固定官方 2.99 归档字节作为夹具，未运行旧候选程序或启动服务。

```powershell
cargo +stable-x86_64-pc-windows-msvc test --manifest-path apps/desktop/tauri/Cargo.toml --locked --offline --target x86_64-pc-windows-msvc --lib infrastructure::windows_official_lifecycle024::tests::team88_bound_empty_home_status_can_start_within_five_seconds -- --exact --ignored --nocapture
```

| 检查 | 状态 | 结果 |
| --- | --- | --- |
| 已绑定空 HOME 的首次 Status | fail | 3,188 ms 返回 `Err(Unreachable)`，`can_start=false`，Cargo 退出 101。首个失败断言为 `bound empty HOME did not prove idle: Err(Unreachable)`（`windows_official_lifecycle024_tests.rs:854`）。 |
| 同名进程的只读权限探针 | pass | `node.exe` PID 20144 位于 session 1。单独使用 `0x1000` 或 `0x100000`，以及组合 `0x101000`，均返回 Win32 5。镜像路径无法确认。与 [r6](../team88-20261129-r6/result.md) 一致。 |
| Start 拒绝与副作用 | pass（复用定向证据） | [r9](../team88-20261129-r9/result.md) 覆盖仅 PID、未知监听、拒绝访问、超时及保存端口的锁竞争。[r10](../team88-20261129-r10/result.md) 补齐显式端口锁竞争。 |
| 本轮夹具清理 | pass | 用例移除 `C:/Users/15119/ocxd024-team88-idle-trjpWV`，复核 `Test-Path=False`。保留失败日志，未操作 PID 20144。 |

[原始 Cargo 日志](cargo-test.log) 的 SHA-256 为 `4c357e799fa9dc39445bda5782b27a38e76b2d7e0898b0da2c0f30af9a7870e4`。

## 共享接口与跨宿主证据

按 [TEAM88 交接](../team88-20261128-r1/shared-interface-handoff.md)，本轮 fetch 得到共享线 `d4d5c07a56b7610e0de0ecde907d2f09a2680114`。仍缺以下两处接线。

- `OfficialStatusSource::fetch_inner_at` 向 `status_with_context` 传绑定的 Desktop data root、可重复读取的 mutation gate 和同一个 5 秒 deadline。
- `port::prepare_start` 接收调用者持有的设置锁。该锁覆盖原生复验、端口选择及成功后的写入和创建。GUI／CLI 必须共用同一流程。创建成功但官方记录尚未可见时，需要在锁内建立另一宿主可读取的启动事实，或将锁持有到该事实可见。首个宿主异常退出时，也须证明所创建进程及其后代已退出，或保留能让后继拒绝的证据。

`require_images_idle` 的首个底层错误是打开 PID 20144 时返回 Win32 5。会话差异、同名或空 HOME 记录均无法建立该进程与受管程序及 HOME 无关的证据。若要收窄全局搜索，需要覆盖该绑定全部生产启动入口的跨宿主事实，将程序根、受管 HOME 和创建边界关联起来，并覆盖记录空窗、首宿主异常退出和遗留启动路径。共享 Status 上下文和端口锁本身不能证明已存在的未知进程不相关。当前保留拒绝，原 30／5／10 秒预算不变。两独立宿主的原语回归见 [r7](../team88-20261129-r7/result.md)。普通桌面的生产验收与同源制品待完成。
