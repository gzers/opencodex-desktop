# TEAM88 Windows 原宿主重启登记

- 源码：feature/024-team86-shared@00a86614acc22459358df7674268b369b3a1a76b
- 合同：docs/024-team88-shared@658272d770381300c100a3282b85e2dd27efda9e，IPC 写集补充 510c5bc4f11295126a2a313bcfbfa6885ef80024
- 状态：accepted:false

待证伪判断：在调用方持 HOME 启动锁的前提下，原宿主不能凭同一次 exit 75 多次登记替换。新登记写入后，后继宿主看到 Pending 必须拒绝常规 Start。

| 检查 | 结果 | 证据 |
| --- | --- | --- |
| 原 Job 仍有成员、目标端口仍有 IPv6 监听、旧代次、超时、官方 PID／端口记录仍存在 | pass | 每项拒绝，随后仍能凭原代次进行一次有效替换登记 |
| 根退出码 75 与正常 Stop 区分 | pass | 正常退出路径拒绝 75，替换推进至 Pending(2) |
| 原代次重用、用新代次重放原 Job 退出 | pass | 原代次不匹配，原退出已使用 |
| 新宿主打开登记 | pass | Pending(2) 持久，常规 begin 拒绝 |
| 真实替换创建、普通桌面首次 Status、GUI／CLI 并发、端口回退、中断与真实启停 | blocked | 等共享首次 HOME 绑定、精确持锁回退及 CLI／IPC 入口闭合。marenben session 3 目前断开 |

两条 MSVC 定向命令均为退出码 0，分别通过 1 项和 6 项，本轮无失败断言。commands.json 记录完整命令和耗时，旁边为原始 stdout／stderr。回归针对登记原语，验证未创建替换实例，不代替生产锁和桌面验收。旧失败继续以既有证据保留。临时重启夹具目录已不存在，按该路径查询无残留夹具进程，见 cleanup.json。未生成新安装器。

固定 2.99 原包面板和自动重启沿用 b72384a9bd5110467932f58cdcd8f9c4ad6c2f8a，父进程中断沿用 4a88be2f92ad6c0249cad8fa156192a78b1bb071。共享缺口沿用 90bb2a42291fcf5019aad02c296ffa1eb9c3fc0b。
