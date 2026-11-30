# TEAM88 Windows 重启代次与原始 Job

- 源码：feature/024-team86-shared@7d273c3ace17f1ab05366f5ba786c560a2cc8045
- 合同：docs/024-team88-shared@658272d770381300c100a3282b85e2dd27efda9e，补充 510c5bc4f11295126a2a313bcfbfa6885ef80024
- 状态：accepted:false

待证伪判断：同一 HOME 里的无关 Job 即使完整退出且根退出码为 75，也不能推进已登记原实例的代次。替换 Job 必须使用新代次的创建凭据，随后才能凭正常退出写入 Closed。

| 检查 | 结果 | 原始记录 |
| --- | --- | --- |
| 同 HOME 无关 Job 完整退出 75 | 修复前 fail | red.*，退出 101，首个产品断言为 exit 75 from a different Job in the same HOME must not advance Pending(1) |
| 凭据类型适配 | 首次编译 fail，随后修正 | compile-first.*，退出 101，E0369，测试遗漏提取代次 |
| 重启绑定、仅一次推进、替换夹具正常退出 | pass，1 项，退出 0 | restart_exit_requires_complete_original_job_and_clear_listeners.*，无关 Job 被拒，原 Job 推进至 Pending(2)，替换 Job 退出 0 并写 Closed(2) |
| TEAM88 原子入 Job、中断后继拒绝与正常退出 | pass，10 项，退出 0 | team88_.*，包括 1 项库测试和 9 项进程测试。测试进程内部子调用未重复计数 |
| 原生登记 | pass，6 项，退出 0 | registration.* |
| 普通桌面首次 Status、生产 GUI／PATH ocx 并发、精确端口回退、生产中断与启停 | blocked | 共享首次 HOME 登记、持锁端口精确回退以及 CLI／IPC 入口闭合仍缺，见 90bb2a42291fcf5019aad02c296ffa1eb9c3fc0b |

MSVC 命令见 commands.json。绿色日志采集后仅将测试辅助函数中的调用拆成两行，测试逻辑相同。定向检查未发现对应夹具进程，成功夹具目录清除，红测夹具原地保留，见 cleanup.json。强制结束的夹具单独记为夹具清理。另一账户的 Node、日常配置及历史失败现场未动。

固定官方 2.99 面板、自动重启及父链证据复用 b72384a9bd5110467932f58cdcd8f9c4ad6c2f8a。脱离和父中断证据复用 4a88be2f92ad6c0249cad8fa156192a78b1bb071。本轮没有安装器产物。
