# TEAM88 Windows 候选 CI 回读

2026-12-01 04:22（UTC+8）。源码 `4db5866c86024e68516069b9caf86c4ba29a8def`，合同 `a06b5540e5c0b3e863d20d5526afe30b446672d6`。`accepted:false`。

本轮核对 [Actions 46500245977](https://github.com/gzers/opencodex-desktop/actions/runs/46500245977) 是否满足同一源码 SHA 的双平台通过条件。作业及步骤原始字段见 `raw/github-jobs.json`。

| 项目 | 结果 |
| --- | --- |
| Windows 格式和严格 Clippy | pass，步骤 7、8。 |
| Windows 后端回归 | in_progress，步骤 10。后续构建与实机 smoke 尚无结果。 |
| release-tools、windows-smoke-evidence | pass。 |
| macOS backend、frontend | cancelled，GitHub 作业记录未给出取消原因。此运行无法作为双平台通过证据。 |

Git 远端仍指向本次 Windows 源码，`main` 仍为已作废的 `9a452c37d`。尚无新的 Mac 接口 SHA。需要共享层交付的创建分流、持锁端口回退及 HOME 权威创建点见 [Windows 创建入口交接](../team88-20261130-entry-closure/handoff.md)。

组合验收等待上述接口。`marenben` 的 session 3 已断开，本轮仅回读 Git 和 CI，无新增桌面试验或清理对象。

2026-12-01 04:44（UTC+8）补充回读。Windows 后端回归（步骤 10）已通过，步骤 11 正在验证私有对象创建时的实际 TokenUser。当前未观察到 Windows 失败步骤，作业尚无终态。制品 `15419460381` 为 `windows-process-token-evidence`，本次回读尚无 MSI／NSIS。macOS backend 与 frontend 仍为 cancelled，未取得取消原因。原始作业字段与制品清单见 `raw/github-jobs-0444.json`。仍为 `accepted:false`。

2026-12-01 04:49（UTC+8）补充回读。Windows 步骤 11 已通过，验证私有对象创建时的实际 TokenUser。步骤 12 正在运行，后续 Windows 步骤及 MSI／NSIS 尚无结果。macOS backend 与 frontend 仍为 cancelled。作业 API 可读取步骤字段，先前的日志请求返回 `404 BlobNotFound`，取消原因无法确认。原始 API 字段见 `raw/github-jobs-0449.json`。远端 Windows 源码为 `4db5866c8`，Mac 集成分支仍为 `b33369498`，共享写集自 `0d6f5ac29` 后在本轮 Windows 分支无新增提交。`accepted:false`。

2026-12-01 04:53（UTC+8）核验制品 15419460381。下载的 ZIP 共 11,482 字节，复算 SHA-256 a23ac81076e8c3411f82e3003463ac6a0bbc57ea9ac5d0038bc89ae3c09bbecb，与 GitHub 制品元数据一致。三个原始 JSON 按 ZIP 成员原字节保存。

- [重启交接夹具](raw/artifact-15419460381-restart-handoff.json) 的 40 项断言通过，覆盖父进程退出后提交、无提交、代次错误、目标错误和退出超时。该夹具未启动产品、未激活窗口、未修改数据根或注册表，未取得产品恢复及性能门证据。固定官方 2.99 的退出 75 与进程树结论沿用此前原包验证。
- [普通账户 Profile](raw/artifact-15419460381-ordinary-profile.json) 已用新进程回读 Known Folder。[清理回执](raw/artifact-15419460381-ordinary-cleanup.json) 确认该 CI 临时账户、Profile 记录、注册表项和目录均已移除，错误列表为空。这是 CI 夹具，与 marenben 的本机组合验收分开。

ZIP 无 MSI／NSIS，不能作为候选安装器。本轮仅下载核验和归档，保留本机失败现场。`accepted:false`。

北京时间 2026-12-01 04:58:57 补充回读。Windows 步骤 12 的隔离原生凭据保护已通过。步骤 13「Verify official managed install upgrade and offline reinstall」自 2026-12-01 04:55:09（UTC+8）开始，当前仍在执行。Windows 作业暂无终态或首个失败断言，后续 MSVC 产品构建和 smoke 仍待执行。作业日志接口返回 `404 BlobNotFound`，不能据此判定步骤失败。原始作业 API 响应见 [github-run-jobs-0500.json](raw/github-run-jobs-0500.json)。无新 Mac 接口提交，普通桌面组合验收仍等待创建入口闭合、持锁回退和 HOME 权威创建钩子。无新增本机试验或清理对象。仍为 `accepted:false`。

北京时间 2026-12-01 05:05:13 补充回读。Windows 受管安装升级与离线重装（步骤 13）及原生依赖诊断（步骤 14）均已通过。MSVC release bins（步骤 15）正在构建，后续制品上传、产品 smoke 和普通账户 smoke 尚未完成。macOS backend 和 frontend 仍为 cancelled，暂无同一源码 SHA 双平台通过或 MSI／NSIS 证据。原始作业 API 响应见 [作业快照](raw/github-run-jobs-050513.json)。本轮无新增实机试验或清理对象。仍为 `accepted:false`。

北京时间 2026-12-01 05:19 的终态回读显示，Actions 46500245977 对源码 `4db5866c86024e68516069b9caf86c4ba29a8def` 的 Windows 作业 `142135988909` 已成功。原始 [作业响应](raw/github-jobs-terminal.json)、[制品清单](raw/github-artifacts-terminal.json)、[构建清单](raw/artifact-15423704841-candidate.json) 和 [复算回执](raw/artifact-sha256-readback.json) 已归档。

| 项目 | 终态 | 证据 |
| --- | --- | --- |
| Windows 后端与 MSVC 产品 EXE | pass | 严格 Clippy、后端回归、MSVC Release、产品 EXE smoke、Node22 原环境回归及证据上传均通过。Windows 作业无失败步骤。 |
| CI 普通账户产品 EXE smoke | pass | EXE 与候选清单 SHA-256 一致，普通令牌与 Profile 已验证，主窗口持续响应。CI 临时 HOME、账户、Profile 记录、注册表项和目录已清除，桌面 ACL 已恢复，错误列表为空。见 [普通令牌与窗口](raw/artifact-15424896647-ordinary-startup.json)、[账户摘要](raw/artifact-15424896647-ordinary-summary.json)、[Profile 清理](raw/artifact-15424896647-ordinary-cleanup.json)。 |
| macOS backend／frontend，build | blocked | backend、frontend 为 cancelled，原因未确认。build 为 skipped。同一源码 SHA 无双平台通过，制品清单无 MSI／NSIS。 |
| marenben 组合验收 | blocked | 远端 Windows feature 仍为本次源码，Mac 候选为 `b33369498`，Mac 交接为 `867cd6a9a`。创建入口闭合、持锁精确回退和 HOME 权威创建点仍待交付。保留先前 2,413 ms 的首次 Status 拒绝及 Win32 5 首错。CI smoke 未覆盖本机首次 Status、GUI／CLI 并发、回退、中断拒绝或正常启停。 |

MSVC 制品 `15423704841` 的 ZIP 长 5,652,735 字节，SHA-256 为 `35d9fc3f6f37d222f7a423204cfd5f6ef40ae1f3a85d73b2bf7bf858c813ebb3`，与 GitHub 清单一致。内部 EXE 长 12,083,200 字节，SHA-256 为 `eaeb9e29e5a9ae85bdce17f3d9633138c8d41f4b5f7b3b7d95ec5a558bc1dfdd`，与构建清单一致。应用源码树为 `74f3b8952e33913552f15b1fc5335de9b4fbcce5`，构建目标为 `x86_64-pc-windows-msvc`。启动证据制品 `15424896647` 的 ZIP 长 2,833,730 字节，SHA-256 为 `ffd01fbf904128b7f19fe42fe486ce46482dc83d0609f7b1bfbe73823ccb6341`，与 GitHub 清单一致。ZIP 经完整复算，Git 保存本回执引用的原始成员。

本次无新增 marenben 试验或本机清理对象。历史失败现场与跨账户 Node 保留。W2、双 SID 和发布暂停。结果仍为 `accepted:false`。
