# TEAM88 macOS 本机回执

源码 `5891cee8c29e1e1259ecb0a56327d46b30933518`。测试起于基线 `5313c83a3c1e7a31312c377d41f0295cc11a6a80` 加工作树补丁，补丁与已推送提交的 `git diff HEAD^ HEAD` 逐字节相同，SHA-256 为 `6dc9f955b2a33f62dc542326386f4c2d6edc1ad3e556e5eeb207f649884b074a`。

| 固定输入 | SHA-256 |
| --- | --- |
| `runtime-bundle.manifest.json` | `e0464990b4ab42a519332ba567f8c866aca712621570c5fc22230eea2d5d5fe3` |
| `runtime-bundle-0.2.24-darwin-arm64.tar.gz` | `5b10c1a888000d54d14783622d9d8330c33f4e1b14a5f163d007337d0424ec7f` |

| 生命周期轮次 | 观测 | 原始日志 SHA-256 |
| --- | --- | --- |
| 基线 | Stop 成功后，紧接的 Status 在 0 ms 返回旧 `Running`，端口和 PID 仍为上一次采样值。断言失败。 | `34c44609c02c57eb3f3373bbcab8e6391b9d078e831658ba654fac8bcc050a21` |
| 修复后第一次 | Stop 后 Status 在 121 ms 返回实时 `Stopped`，`can_start=true`，PID 和端口为空。沙盒阻止 `/bin/ps` 读取受控子进程环境，断言失败。 | `7550b28b6ed2628bf2b62879d3bae8def56a20fc8bae0dfd36c6b055f8d1b864` |
| 确认轮 | 官方 2.99.0 完成首次 Status → Start → Status → Stop → 立即 Status。前后均实时 `Stopped` 且 `can_start=true`，确认受控子进程使用夹具内 Desktop 私有 `CODEX_HOME`。退出码 0。 | `8828a87ecfc08f71323871857c35c844eb3f819503b5ef9f8d227b4400d9d343` |

确认轮从沙盒外运行只读 `/bin/ps` 观测命令。产品仍处于隔离中，外网连接和真实 `.codex` 读取均明确被拒绝。清理前后无残留进程，夹具已删除，真实 `.codex` 的 inode、权限和 mtime 一致。原始证据目录分别为 `ocxd024-status-evidence-ffgcjhsi`、`ocxd024-status-evidence-gq6g9gfs`、`ocxd024-status-evidence-wqbc0742`，均保存在 macOS 临时目录，失败轮次原件独立保留。

工作区编译、Rust 格式检查、严格 Clippy 和差异检查通过。全量回归原轮 2,164 项通过、22 项失败、29 项忽略。21 项被 `/private` 安装目录保护拒绝，1 项因隔离 PATH 中缺少 Node 失败。原轮另跑的 metadata 进程树清理通过。第二轮改用用户目录内的临时 HOME／TMPDIR，2,185 项通过、1 项失败、29 项忽略，另跑的 metadata 进程树用例通过。最后一项报告未发现测试 Node；仅调整 PATH 没有满足绝对入口要求。第二轮观测到真实 ~/.codex 的 mtime 变化，原因没有归因，因此该轮不作为日常配置原状的证据。前两轮日志分别保存在 ocxd024-macos-regression-evidence-hhutangb 和 ocxd024-macos-regression-evidence-kxecmo8f。

## 本机回归确认轮

在源码 `5891cee8c29e1e1259ecb0a56327d46b30933518` 上复验。使用用户目录内独立 HOME、TMPDIR 和绝对 Node 26.8.1 入口。工作区回归放在沙盒中，保留 Unix socket 与回环，拒绝外部 IP 连接和真实配置访问，仅放行当前源码 worktree 及访问它所需的父路径元数据。实际 `~/.codex` 读取探针返回 `Operation not permitted`。metadata 用例沿用临时 HOME 和 TMPDIR，在沙盒外单独运行，以便系统 `/bin/ps` 验证进程树。两个命令均以 0 退出，测试夹具已删除。

| 命令范围 | 结果 | 原始日志 SHA-256 |
| --- | --- | --- |
| Cargo 工作区，启用 `integration-test`，跳过单独执行的 metadata 用例 | 合计 2,433 项通过、0 项失败、52 项忽略，含隔离子进程报告。主库 2,186 项通过、29 项忽略、1 项转为单跑。 | `beefd2ad3ebe3f91886479acb302b1291a502a93cf3a8c1cfcc00f10ee11ba04` |
| metadata 超限与超时进程树清理用例 | 1 项通过、0 项失败 | `1f630abae920a412b3c4ec93b8c86e84d7fcfcef3fdedf00a43d65db9a0b5492` |

确认轮目录为 `ocxd024-macos-regression-evidence-jswfmy9r`，`summary.json` SHA-256 为 `63660fe0661facd4b5dd281700554d1197bde063597a2c93fc2dae22f6580150`。以下沙盒诊断目录与失败原件继续保留，夹具均已删除。

| 轮次 | 首错与结果 | 日志 SHA-256 |
| --- | --- | --- |
| `ocxd024-macos-regression-evidence-xu47fl_2` | worktree 位于真实 `~/.codex` 下，初始沙盒禁令阻止 Cargo 读取项目，未执行用例。 | 工作区与 metadata 均为 `cd90f42ce278176b944bd01e8c5fdfaf5e9676670102618db462055595b238eb` |
| `ocxd024-macos-regression-evidence-9ga_5g6_` | 完整网络限制阻断三个 Unix socket IPC 用例，系统 `/bin/ps` 因沙盒返回 EPERM。主库 2,183 项通过、3 项失败、29 项忽略，metadata 单跑失败。 | 工作区 `cad398ef15c5e2a9f4cc8a49d335cfdbe21e5fc7aa5853026244c732f04f0a92`，metadata `3b1f4bba85de4353a850a2c675d27181c46a0c5c2f9d0f63f88f59a85b5c74d8` |

本回执证明该 SHA 的 macOS 后端与隔离生命周期。签名 DMG、GUI 验收和 Windows 生产验证仍待完成，总体 `accepted:false`。 [对应 CI](https://github.com/gzers/opencodex-desktop/actions/runs/46264124172)
