# TEAM88 Windows 固定官方 2.99.0 重启取证

2026-11-30。`accepted:false`。合同 `658272d770381300c100a3282b85e2dd27efda9e`，写集修订 `510c5bc4f11295126a2a313bcfbfa6885ef80024`。特性分支基线 `5891cee8c29e1e1259ecb0a56327d46b30933518`。探针和原始日志见同目录，17 个文件逐一复算 SHA-256。

待证伪判断：固定包在受监督面板或自动重启时可自行产生替代监听者，应用层 detached 可使进程脱离既有 Windows Job。另检验退出外层包装与退出运行端直接父进程是否等价。

| 对象 | SHA-256 |
| --- | --- |
| 完整 Windows 运行包 | `14ef6025a9554e9b37ae2bce0c32d6206a4f82ccacb3d07ade20d5e3adaacba7` |
| 内含 npm 2.99.0 归档 | `b920ba0214a046e3c6a73447933ea467d52368d1eefb300e274394247414259c` |
| 运行包 manifest | `42539a22dde96977d7575077d3e27e4537fe2794a46c07c565a73cedb7a11a1a` |

| 场景 | 状态 | 实测 |
| --- | --- | --- |
| r1 受监督面板 | fail | 6,188 ms 就绪，0.8 秒读取超时，首错 `panel request returned None`。未显式传端口，原 launcher 探查了日常 10100。r2 起明确使用隔离回环端口并在 POST 前核对监听 PID。 |
| r2 受监督面板 | pass | Python → Node 147816 → Bun 114444。HTTP 202，Node 与 Bun 自然退出 75，触发后 2,296 ms 核对 Job 与监听清空，无替代。 |
| r2 外层包装退出 | pass | Python 146556 由夹具结束为 242，直接父 Node 133844 仍在。HTTP 202，Node 与 Bun 138320 自然退出 75，2,453 ms 核对 Job 与监听清空。 |
| r2 面板直接父退出 | blocked | Node 145572 由夹具结束为 242，Bun 149296 退出 0。POST 前首错 `restart target is no longer the pinned fixture`，仍有运行记录。 |
| r2 自动重启直接父退出 | blocked | Node 135228 由夹具结束为 242，Bun 140848 退出 0。2,016 ms 后 Job 与监听清空，仍有运行记录，缺少实际重启触发证据。 |
| r2 受监督自动重启 | pass | 隔离副本的 package.json 以相同字节换入新文件 ID。Node 148884 与 Bun 149068 退出 75，8,344 ms 后 Job 与监听清空，无替代。 |
| r3 启动即未监督的面板 | pass（对照） | HTTP 202，Bun 129680 创建替代 Bun 146428（FILETIME 134404893831638672）。替代 `in_job:true`，127.0.0.1:52574 健康 200，触发后 12,062 ms。原 Node 和 Bun 在采样时仍存活。 |

受监督路径的 75 是重启信号。实际使用的固定包源码为 npm 归档内 `src/server/management/system-restart.ts`、`src/lib/system-restart-contract.ts`、`bin/ocx.mjs`。面板在 drain 后重判监督，未监督路径可创建 detached 替代。须在持锁且核实原 Job 整树退出后才允许受管宿主替换。直接父退出用例停在重启前，生产中断后的分支仍待闭合。

原探针清理及补查显示记录进程和 52574 监听已退出。强制夹具清理和退出 75 单列，正常 Stop／Closed 未验收。隔离运行树保留本地；归档仅含探针与日志。旧失败现场、跨账户 Node 和 marenben 保留。

## Mac 接口接续请求

- `modules/runtime/port.rs` 的 `StartPortPlan::commit(self)` 在文件替换后仍可因读回失败返回错误。需要原 `PortSettingsGuard` 下精确恢复原文件存在性、字节、revision 并读回，覆盖写后失败及创建前预算耗尽。确证未创建且回退验证成功才可撤销 Pending。
- `modules/runtime/terminal_cli.rs::{forward,forwarding_command}` 尚有直启及替换入口。请经同一 HOME 锁、受管生命周期 IPC 或显式拒绝闭合，并回交确切 SHA、可达命令范围及定向测试。现有 IPC 使用同一 ProcessRunner。
- Windows 继续原生操作结果分类及保守登记。移除全机镜像扫描、普通桌面并发、回退、宿主中断与正常启停联验，均以接口闭合及同源候选为前提。原预算 Start／Status／Stop 为 30／5／10 秒。
