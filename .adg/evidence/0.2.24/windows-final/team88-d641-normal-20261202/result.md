# TEAM88 Windows 普通桌面预检（2026-12-02）

源码 d6413dad2aecd6c7c8506a0e6cb0e4493ecf223e，交接 fd84dd8efca8dbbd92e3c5f2198fe3e5c02dde88。accepted:false。

| 检查 | 本轮结果 |
| --- | --- |
| Windows 离线 MSVC dev 构建 | Desktop、ocx、ocxd 成功，退出 0，耗时 2 分 40 秒；本轮制品是本地测试程序。 |
| Windows cargo test --lib commands::data_root::tests | 12 通过，0 失败，退出 0。 |
| 前端类型检查、构建及设置页回归 | 构建退出 0，两套设置页测试分别 7、25 通过。 |
| 普通用户入口预检 | 逐文件摘要见 payload.json；入口拒绝错误 SID，退出 1。公开目录等候原普通桌面运行。 |
| 真实切根、重开、PATH 登记、GUI 与 CLI 并发、正常启停和还原 | 待 marenben 通过设置页操作。首次冷开和就绪后状态须分别记录。 |
| 清理 | 临时编译副本四个文件逐个校验后已清除。桌面输入保留供实测，其他账户 Node 和旧 Pending 现场保留。 |

复用前轮原始证据 833dc82a1。旧首次冷开 1.4 ms，首错 fresh: unexpected can_start；就绪后 Fresh 3290.5 ms，Pending 3915.5／3068 ms。本轮尚无普通用户首次 Status 测量值。预算 Start／Status／Stop 为 30／5／10 秒。
