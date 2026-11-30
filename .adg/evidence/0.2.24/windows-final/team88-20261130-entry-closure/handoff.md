# TEAM88 Windows 创建入口核对与共享交接

2026-11-30。源码 `4b350199a4eb20794d977aad84f6fb1e491fe414`，合同 `658272d770381300c100a3282b85e2dd27efda9e`，IPC 写集补充 `510c5bc4f11295126a2a313bcfbfa6885ef80024`。`accepted:false`。

待证伪判断是产品支持的创建或替换入口仍可绕过受管 HOME 的端口锁及原生登记。此轮核对固定包与产品源码，复用既有实测。固定 Windows 完整包 SHA-256 `14ef6025a9554e9b37ae2bce0c32d6206a4f82ccacb3d07ade20d5e3adaacba7`，内部 npm 2.99.0 SHA-256 `b920ba0214a046e3c6a73447933ea467d52368d1eefb300e274394247414259c`。

| 入口 | 创建条件与源码依据 | 状态及负责方 |
| --- | --- | --- |
| Desktop GUI、托盘、菜单、已连接的生命周期 IPC | 产品 `commands/mod.rs`、`modules/ipc/service.rs::execute_ipc_lifecycle`、`infrastructure/process_runner.rs:876–886`。识别固定 Windows 官方运行时后，Start 与 Restart 的创建段走 `windows_official_lifecycle024`。 | 受管分支已接同一端口锁。Windows 在接线后复验实际分发与普通 runner 兜底边界，真实 GUI／PATH 并发尚无通过证据。 |
| PATH `ocx.exe`、固定包 launcher | 产品 `terminal_cli.rs::forward / forwarding_command` 按绑定 HOME 向选定 Node 转交 argv。`OCX_NO_DESKTOP_HANDOFF=1` 关闭 launcher handoff。官方 `bin/ocx.mjs:1317–1484` 与 `src/cli/root.ts:40–165` 仍有分发、预解析与 shim 修复逻辑。 | 源码查到可透传创建参数，入口闭合受阻。Mac 给出固定 argv 白名单和 IPC 路由。只读候选如固定 `--version` 须按真实调用确认标准流与退出码，别名及附加选项单独验证。 |
| 官方直接及隐式创建 | `start`，确认有缺口时的 `ensure`，裸 `gui` 和无活实例的 `restart`。官方 `src/cli/index.ts:821–883`、`ensure-desktop-cold-start.ts:69–127`、`dispatch.ts:515–545,674–678`。Codex shim 在 Windows 直调 Bun `ensure`（`src/codex/shim-templates.ts:215–236,286`）。 | 源码审查。Mac 对产品暴露的入口转交受管宿主或在创建前拒绝。Windows 核对私有脚本调用者以及普通 runner，手工指定同一 HOME 的范围按产品书面裁定处理。 |
| 官方服务、计划任务、SCM、托盘及内部 helper | `service`、`tray`、`codex-shim`、`__tray-start`、`__tray-restart`、`__tray-host`。官方 `src/cli/dispatch.ts:553–612,650–672`、`src/service/cli.ts:280–390`、`windows-ops.ts:826`、`src/tray/windows.ts:639–798`。 | 源码审查。Mac 收口产品转发；Windows 验证针对同一 HOME 的既有 SCM、计划任务、托盘启动途径及外部监督证据。 |
| 同步、连接、更换运行包 | `sync` 的重启分支、显式重启目标、`link` 的隧道重连、面板 `POST /api/link/join`、`update` 和内部 worker。官方 `src/cli/sync-command.ts:85–97,148–157`、`link-apply-restart.ts:51–64`、`link.ts:358–369`、`src/server/management/link-routes.ts:146–167,256–262`、`src/update/job-pinned-start.ts:10–38`、`job.ts:930,1325,1959`、`src/cli/index.ts:687`。 | 源码审查。Mac 收口透传及 helper；Windows 核对产品可达的面板与运行包替换，缺调用边界时交回具体路由。 |
| 固定官方面板与自动重启 | `POST /api/system/restart` 和内部自动重启。官方 `src/lib/system-restart-contract.ts:104–136`、`src/server/management/system-restart.ts:259–263,335–341,476–508`，涉及直接父核验、监督退出 75、服务及 detached 分支。 | 固定包已有实测。Windows 负责退出 75 的后继登记与旧 Job 整树退出核验。仍需证明产品支持的替换操作均受登记约束。 |

## 共享接口请求

已经交付的 `0d6f5ac29a47b72bd0df8d762385834f5544677e` 提供 Status 上下文和 `PortSettingsGuard::lock_for_start`。Windows 原生 `prove_managed_home_idle` 供 Status 与 Start 共用。Start 持同一设置锁跨复验、挂起创建、Resume 与首次正面观察。待交付项如下。

1. **HOME 创建边界，需指定唯一写者。** `modules/data_root/startup_v2.rs::resolve_with_install` 在验证数据根与 HOME 后调用通用目录创建。固定运行包就绪且内部 HOME 已绑定时，提供接入 `Registration::provision_home` 的权威创建点，由原生层独占创建最后一级并登记 `Fresh`。需标明已存在目录和自定义 HOME 的处理，不把既有空目录追认为首次创建。Windows 提供原生登记；该共享文件写者由集成线在 Git 确认。
2. **持锁端口回退，Mac。** `modules/runtime/port.rs::StartPortPlan::commit` 需要保留同一 `PortSettingsGuard` 下的恢复与回读能力。保存路径需覆盖文件替换成功但读回失败、提交后创建前预算耗尽及可确认未创建的错误。回退核验原存在性、字节和 revision，显式端口保持只读。仅在确证未创建且回退读回通过后撤销本次 Pending；创建结果未知或回退失败保留 Pending。
3. **产品入口闭合，Mac 与 Windows。** Mac 回交 `terminal_cli.rs::{forward,forwarding_command}` 及约定 IPC 文件的提交 SHA、准确 argv 白名单、生命周期分流及回归。Windows 验证固定包与原生入口的实际覆盖和监听。合同所列支持路径闭合后，再以当前 SID、绑定对象、登记、运行记录及双栈监听替代 `process.rs::require_images_idle` 的全机扫描。若面板或运行包仍有无法限制的产品旁路，明确记录入口并交产品裁定。

## 实测基线与剩余验收

| 项目 | 状态 | 首错、证据或判定 |
| --- | --- | --- |
| 固定包受监督面板、自动重启、外层 Python 退出 | pass（原包探针） | Python → Node → Bun。面板 HTTP 202 后 2,296 ms 确认 Job／监听清空，自动重启 8,344 ms，同样传播 75。外层退出对照仍传播 75。首错 `panel request returned None`，换隔离回环端口后通过。原日志见 `b72384a9bd5110467932f58cdcd8f9c4ad6c2f8a`。 |
| 无监督 detached 与 202 后直接父退出 | pass（原包观测） | 无监督对照可创建 detached 替代；本轮禁止 breakaway 的 Job 仍约束替代。202 后结束直接父的对照为 Node 242、Bun 0，2,157 ms 后 Job 无活动成员且无监听。累计成员数 263→266，短命子进程行为未定。清理及生成首错见 `4a88be2f92ad6c0249cad8fa156192a78b1bb071`。 |
| 原生首次目录创建与原生回归 | pass（组件） | 至少完成 `Fresh` 与 `AlreadyExists` 区分，首错 `E0463`，指定 MSVC rustc 后通过。见 `d254ea42ccbedcacfc42902dcba03c7707cc0522`、`d59636a240b8e8994a8b17d90574c60f2c2c5604`。 |
| 普通令牌首次 Status | fail（上轮实机） | 2,413 ms，`Unreachable / can_start=false`。首拒绝是 普通用户查询跨账户 `node.exe` PID 16088 时 `OpenProcess` 返回 Win32 5。现有跨账户 Node 保留。见 `a2a37fe0896c601bdeb798b22b1fa92d3c12ddc6`。 |
| 真实 GUI／PATH 并发、端口精确回退、异常后的未知拒绝与正常启停 | blocked（组合验收） | 复用独立原生中断证据。收到共享 SHA 后用普通 `marenben` 全新绑定 HOME 进行组合验证。首次 Status 5 秒内可信空闲后，验 GUI／CLI 至多创建一次、两种端口初态精确回退及中断未知拒绝；正常 Start／Status／Stop 为 30／5／10 秒。正常 Closed 还需根退出 0、Job 整树退出、双栈无监听、运行记录缺席。 |

本次为源码核对，无新起进程、安装或测试清理。旧失败文件与跨账户进程保留。退出 75 与强制夹具清理分别记录。W2、双 SID 和发布暂停。
