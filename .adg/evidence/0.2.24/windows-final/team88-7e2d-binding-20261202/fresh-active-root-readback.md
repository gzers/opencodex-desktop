# 普通账户设置页切根后的指针读回

2026-12-02，普通账户 marenben，源码 7e2d2cd35b47d60c64224d0314954a1d514cd9fd。目标为 `C:\Users\marenben\codex-desktop`。此回执对应 fresh-20261202T0837547561690Z.json。

用户在设置页点击确认后，从同一账户执行了只读命令。原始命令与输出如下。

```powershell
(Get-Content -Raw -LiteralPath "$env:USERPROFILE\.codex-desktop\desktop\manager-location.json" | ConvertFrom-Json).activeRoot
\\?\C:\Users\marenben\.codex-desktop
```

- 本地环境准备通过。北京时间 16:40:37.593 记录 `integrated runtime provisioned and verified`。
- 设置页切根未通过。界面曾报告「面板或安装任务仍在运行，暂时不能切换路径」，随后读回的 activeRoot 仍是带点旧根。截图与每次点击之间没有逐次关联日志。
- 采集脚本首错为 `Desktop still running after tray exit.`。脚本在检查退出时结束。后续人工读回独立确认目标未保存。重开后三条路径尚未验收。
- 两份旧根已按同轮时间戳备份保留。未将强退计为正常退出。

共享层交接：请在 `apps/desktop/tauri/src/commands/data_root.rs::change_binding` 为各个返回 `blocked/running` 的分支记录可区分的原因。存储写入冻结、安装 lease、运行状态和更新状态都可能触发同一句界面提示。现有证据不足以归因到其中一项。保留拒绝保护，待有可区分的诊断或修复后复验保存与重开。
