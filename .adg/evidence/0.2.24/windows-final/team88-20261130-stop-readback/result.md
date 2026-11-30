# TEAM88 Windows 停止回读与登记检查回执

2026-11-30，accepted:false。合同 658272d770381300c100a3282b85e2dd27efda9e，IPC 补充 510c5bc4f11295126a2a313bcfbfa6885ef80024。

待证伪判断为原 Job 退出后，即使服务端口上出现不同地址或不同协议族的接替监听，停止读回也应拒绝。登记编码修正后应保留原格式，并通过产品 Clippy。

| 项目 | 状态 | 源码与结果 |
| --- | --- | --- |
| 修前停止读回 | fail | 基于 ecaeca732 加入回归后，进程测试退出 101，3,476 ms。首错为 exit readback missed a replacement listener at 0.0.0.0:57656。误用库测试目标运行零项的原日志也保留。 |
| 修后原生停止读回 | pass | 02d667061a23f3d93370a9e14dad3768a6c72be4，14 通过，退出 0，3,224 ms。服务端口覆盖 IPv4 与 IPv6，原 Job 的其他端点继续精确匹配。 |
| 产品生命周期 | pass | 同上，13 通过、9 忽略，退出 0，98,196 ms。忽略项不计通过。 |
| 修前产品 Clippy | fail | Actions 46362709896 同类错误本地复现，退出 101，135,969 ms，首错为 registration.rs:36 的 clippy::chunks_exact_to_as_chunks。 |
| 修后 Clippy 与原生登记 | pass | 8c2512593e9bc6d29a3864837bcf7922b2ae6ba0。Clippy 退出 0，78,880 ms，仍有 Cargo 的既有 rusqlite 清单提示。登记 4 通过，退出 0，7,737 ms。 |
| 普通桌面首次 Status 与完整启停 | blocked | 继续采用 a2a37fe0896c601bdeb798b22b1fa92d3c12ddc6 基线。HOME 首次创建、持锁端口回退及终端创建入口仍等共享交付。详见 d59636a240b8e8994a8b17d90574c60f2c2c5604。 |

主要命令在 Windows MSVC 工具链执行。

```text
cargo test --manifest-path test/windows024-native/Cargo.toml --locked --offline --test process
cargo test --manifest-path apps/desktop/tauri/Cargo.toml --locked --offline --lib windows_official_lifecycle024 -- --test-threads=1
cargo clippy --manifest-path apps/desktop/tauri/Cargo.toml --locked --offline --workspace --all-targets -- -D warnings
cargo test --manifest-path test/windows024-native/Cargo.toml --locked --offline --lib registration -- --test-threads=1
```


原始日志及清理回读见同目录，按 SHA256SUMS 校验。停止回归所查 PID、监听及夹具目录均无残留，登记夹具也已回读为空。保留旧失败现场、marenben 及其 Profile、跨账户 Node。本轮保持 Start／Status／Stop 30／5／10 秒预算。W2、双 SID 和发布暂停。

