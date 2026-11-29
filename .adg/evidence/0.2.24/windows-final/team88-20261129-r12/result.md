# TEAM88 Windows 拒绝启动后的空槽复查

accepted:false

待证伪判断：PID-only 拒绝留下的空本地槽可以安全复查。其它本地动作持槽锁时，Status 立即返回未知。槽空闲时，Status 持独占槽锁重新进入完整空闲判定。

源码 `715146b7db60c9e141e9c953086738b1fbf575f1`，Windows x64 MSVC。

| 检查 | 状态 | 结果 |
| --- | --- | --- |
| PID-only Status／Start | pass | Status 1.5846 ms 返回 `Unreachable`，Start 3.0491 ms 返回 `windows024_owner_unknown`。PID 文件字节及 HOME 成员未变，未生成设置或锁文件，槽无 Owner。Cargo 退出 0。 |
| 拒绝后的空本地槽 | pass | 占用槽未调用 mutation gate。移除夹具 PID 文件后，空槽在持独占 guard 时进入 gate，gate 阻断时仍返回未知。 |
| Status 的端口设置锁、IPv4／IPv6 未知监听及截止时间 | pass | 持锁或存在未知监听时返回 `Unreachable`，截止时返回 `Timeout`。设置与监听断言通过。测试进程 PID 120480，退出 0。 |
| 全新已绑定空 HOME 的首次 Status | fail（沿用 r11） | 3,188 ms 返回 `Err(Unreachable)`，`can_start=false`，退出 101。首个失败断言 `bound empty HOME did not prove idle: Err(Unreachable)`。底层首错为查询 `node.exe` PID 20144 时 `OpenProcess` 返回 Win32 5。 |
| 夹具清理 | pass | 两个新增用例均显式移除临时根。复核当前 Profile 下无 `ocxd024-team88-pid-*`／`ocxd024-team88-denial-*`，测试二进制进程已退出。旧证据保留。 |

```powershell
cargo +stable-x86_64-pc-windows-msvc test --manifest-path apps/desktop/tauri/Cargo.toml --locked --offline --target x86_64-pc-windows-msvc --lib infrastructure::windows_official_lifecycle024::tests::team88_bound_home_pid_only_blocks_idle_and_start -- --exact --nocapture
& $testExe infrastructure::windows_official_lifecycle024::tests::team88_bound_home_rejects_locked_port_and_unowned_ipv4_and_ipv6_listeners --exact --nocapture
```

第二条使用 Cargo 日志中同一 MSVC 测试二进制。

- [Cargo 原始日志](cargo-test.log) SHA-256 `a754ba18df245314dd5c1d44cb4a216983bc203f11a2b38debfca62c4f72a533`。
- [端口回归 stdout](port-lock-listener-timeout.log) SHA-256 `bb2a251e7d31c44baf9a3594b38569ae4436d0ea834e06c98fe51b45895a9b70`。
- [端口回归 stderr](port-lock-listener-timeout.stderr.log) SHA-256 `90c9847bc679bd49d3e54a614d226146e533d9f7429b5d141945f787b271a8bc`。

[空 HOME 失败原件与共享缺口](../team88-20261129-r11/result.md)。首次空 HOME、两独立生产宿主、同源安装器以及普通桌面仍待验。原 30／5／10 秒和未知拒绝保持。
