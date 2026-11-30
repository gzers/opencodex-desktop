# TEAM88 Windows 严格检查与原生回归

2026-12-01（Asia/Shanghai）。源码 `4db5866c86024e68516069b9caf86c4ba29a8def`，父提交 `9d909f1263f6c78c4bc12e43c5a8440fd4606b9e`。`accepted:false`。

待证伪判断是两个 Clippy 修复会改变挂起创建时的 Job 归属，或让不可查询的进程被判为空闲。Windows 定向测试继续要求拒绝访问时返回拒绝，强制退出与正常退出分别记录。

| 项目 | 状态 | 退出码与首个结果 |
| --- | --- | --- |
| 严格 Clippy 初次运行 | fail | 101，首错是生产构建未使用 `OwnedRuntime::create_suspended`，随后是 `read_idle_settings` 的多余借用。 |
| 修改后首次复跑 | fail | MSVC 工具链混用导致 `E0463`，先报告缺少 `vswhom`，随后是 `winreg`。原日志保留。 |
| 对齐稳定 MSVC 后的严格 Clippy | pass | 0，既有 `rusqlite` manifest 警告仍有记录。 |
| `cargo fmt --all -- --check`、`git diff --check` | pass | 均为 0。 |
| `team88_process_joins_job_at_suspended_creation` | pass | 0，正常夹具创建挂起线程时已在原 Job，退出 0 后 Job 空且 stdout 核验通过。拒绝夹具强制退出 241，保留 `Pending(1)`。 |
| `team88_selected_image_scan_rejects_the_unqueryable_fixture` | pass | 0，`OpenProcess` 返回 Win32 5，原生扫描拒绝。该夹具强制退出 242，Job 活动成员归零。 |
| 同一源码 SHA 的 GitHub Actions | pending | [CI 46500245977](https://github.com/gzers/opencodex-desktop/actions/runs/46500245977)，推送后已排队。 |

严格检查命令为 `cargo clippy --locked --offline --manifest-path apps/desktop/tauri/Cargo.toml --target x86_64-pc-windows-msvc --workspace --all-targets -- -D warnings`。两条回归的实际命令和退出码见原日志。

原始日志 SHA-256。

```text
7bc57b5a0174ed627f28d39ce945c0590009b89421d8f486f68f1207f7eec58f  raw/team88-clippy-20261130T1945444370353Z.log
0a3ff0a3a4b32a8a5cd7ae891ce8ce365e30bbcbd250c03cfd994e8d69202120  raw/team88-clippy-fix-validation-20261130T1950247987896Z.log
fabe4aa47aff5d1a18a4afd96083388f95536be990374c9a4d789be26401cb5c  raw/team88-clippy-fixed-20261130T1948009448712Z.log
a353e10649639c1f28838900894778ce43f6cd7a4897e961aa7746edf0971f02  raw/team88-clippy-msvc-20261130T1948330398084Z.log
```

清理复查见 `raw/cleanup-readback.json`。本轮强制退出只属于测试夹具清理。旧失败文件、`marenben` 账户及跨账户 Node 保留。

普通用户生产首次 Status、真实 GUI／PATH 并发、端口精确回退、中断拒绝和正常启停仍待组合验收。共享依赖及负责方见 `../team88-20261130-entry-closure/handoff.md`。Start／Status／Stop 保持 30／5／10 秒。W2、双 SID 和发布暂停。
