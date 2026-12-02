# 普通模式绑定往返验证

2026-12-02。在源码 ec71fa48074b62bc91f2407a92eebe7bb9fbfd20 上临时加入 Windows 定向用例，未改变产品代码。MSVC 通过离线构建，命令如下。

~~~text
cargo test --offline --target x86_64-pc-windows-msvc --manifest-path apps/desktop/tauri/Cargo.toml --lib team88_reference_roundtrip_locked -- --nocapture
~~~

开发账户在临时 Profile 夹具中调用产品原生绑定函数。目标目录持有实例锁时切换返回 Blocked，指针字节一致。释放目标锁后，持有当前绑定要求的锁，通过 reference-only 切出、重新解析启动绑定、切回、再解析。两次均返回 RestartRequired。默认指针及元数据往返前后逐字节相同，临时目录清理成功。退出码 0，1 passed，0 failed，用例 0.08 秒。该用例没有经过普通桌面 IPC、正式终端登记或服务并发启动。

已部署普通账户快照入口 snapshot-normal-r1.ps1，SHA-256 77E81DC7B1B441A5CF2D3E6095F751646C9BF20E3DDA4999DF1D6B2E8FD316CD。Windows PowerShell 5.1 语法检查通过，开发账户调用因 SID 不符按预期退出 1。Public 中 10 个程序包成员大小和 SHA-256 均与固定清单一致。另一项拟复制脚本并替换身份条件的合成验证被执行策略拦截，未运行。普通账户的私密快照、正式登记、PATH 还原和并发验收仍待实际回执。

本次只读快照入口仅向账户内的新私有目录复制默认指针、元数据、用户 PATH 原始类型和值以及验证过的载荷。公开回执仅含步骤、身份、计数和核验结果。现有 Desktop 23508/session 3 和其他账户 Node 20144/session 1 在进程查询时仍在。保留冷开首错 fresh: unexpected can_start。accepted:false。

复现用例已独立推送到 codex/team88-normal-binding-regression，提交 e30876a6c9b6ab3e1fac4bcb4245f2cde0d5a2eb。该提交只添加上述用例。MSVC 定向运行退出码为 0，另有 1860 个测试被过滤。实机验收继续使用 ec71fa480。

实际 IPC 入口 service.rs::switch_data_root 会刷新当前状态，只在 Stopped 或 NotFound 时继续，随后检查当前绑定、更新事务、持锁情况及目标路径。save_reference 成功后仍须重开 Desktop 并核对实际绑定。

普通账户 session 3 已完成私密快照。公开回执 normal-private-20261202T0213211581880Z.json 的 SHA-256 为 E9E55A9B2F81DA86C26A831FB7F3C613FE37CF9A818F5B527D5D181D94B5CB85。绑定与用户 PATH 快照校验通过，10 个载荷文件校验通过，firstError=null。真实并发、正常停止和还原仍待验证。
