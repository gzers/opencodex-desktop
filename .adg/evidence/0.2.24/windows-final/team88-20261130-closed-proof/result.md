# TEAM88 Windows 正常停止与重启退出的登记回归

2026-11-30，`accepted:false`。源码 `895e65d5fd3644e0121b8b8f98755553bb2454bd`。合同 `658272d770381300c100a3282b85e2dd27efda9e`，IPC 写集 `510c5bc4f11295126a2a313bcfbfa6885ef80024`。命令、退出码和总耗时见 run.json，原始输出见各 stdout/stderr 文件。

待证伪判断为登记会在官方运行记录残留、代次错误或监督重启退出后误写 Closed。

| 项目 | 状态 | 证据 |
| --- | --- | --- |
| 固定官方 2.99.0 面板与自动重启 | pass / blocked | 复用 b72384a9bd5110467932f58cdcd8f9c4ad6c2f8a。Python → Node → Bun；受监督面板 HTTP 202，2,296 ms 内自然退出 75 并查空 Job 和监听；自动重启 8,344 ms。未监督替代虽 detached 仍在 Job。Node 直接父进程退出后 Bun 自然退出 0，父进程消失后的触发仍 blocked。历史首错 panel request returned None，换隔离端口复验成功。 |
| MSVC 跨打开登记 | pass | 退出 0，未决保留，错代次拒绝。 |
| MSVC 正常停止登记 | pass | 退出 0，PID 记录仍在或代次错误时拒绝写 Closed。退出 0、Job 清空、双栈监听及两项官方记录均缺席后，15.4166 ms 写入 Closed(1)，后继 38.1097 ms 读回。 |
| MSVC 重启退出登记 | pass | 退出 0，原树未清、监听冲突或截止时间耗尽时拒绝；原 Job 清空且根退出 75 后，重开仍为 Pending(1)，后继 begin 拒绝。 |
| 普通桌面首次 Status | blocked | 复用 a2a37fe0896c601bdeb798b22b1fa92d3c12ddc6。2,413 ms 返回 Unreachable / can_start=false，首拒绝 require_images_idle → 跨账户 Node OpenProcess 返回 Win32 5。保留该 Node，现有候选条件未变。 |
| 真实 GUI／PATH ocx 并发、精确端口回退、中断拒绝、正常启停及监督替换 | blocked | 等权威首次 HOME 登记、原端口设置锁下精确回退和 CLI／IPC 创建入口闭合。现生产代码保留退出 75 的原 owner；替换尚未接入。 |

本次定向回归无失败断言。两个运行夹具均在 USERPROFILE 下，目录、夹具进程、三个监听端口均清空，没有强制清理。另一次宽过滤 exit 测试通过 10 项，其中包含使用 TEMP 的既有底层测试，不能计入普通桌面或 Profile 绑定验收。保留旧失败现场、marenben 账户和 Profile。Start／Status／Stop 各保持 30／5／10 秒。候选 MSI／NSIS 待同源 CI 和实机验收，本轮无 W2、双 SID 或发布。

共享方可直接接续 d59636a240b8e8994a8b17d90574c60f2c2c5604 中的具体接口请求。Windows 接入时会把登记代次与该次保留的 Owner 绑定，正常退出回读和监督重启分别处理。
