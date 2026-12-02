# Windows 设置切根实机回执

源码 `7e2d2cd35b47d60c64224d0314954a1d514cd9fd`，普通账户 marenben，session 3。accepted: false。

| 检查 | 结果 | 证据 |
| --- | --- | --- |
| 实例预检 | blocked | 080321 回执在 preflight 拒绝非预期 Desktop 实例。该次未执行保存。 |
| 选定新根并确认 | fail | 截图显示目标为 `C:Usersmarenbencodex-desktop`，界面首错为「未能确认面板运行状态，暂时不能切换路径；请接入面板并重新检查后重试。」 |
| 指针读回 | fail | 080542 回执的 before 与 afterSave 相同。操作者随后从固定锚点读取 activeRoot 仍为 `\?C:Usersmarenben.codex-desktop`。脚本首个失败断言为 `Saved pointer does not identify requested target.`。 |
| 托盘退出、同制品重开、三路径核对 | blocked | 保存的前置条件未通过。 |

在此 SHA 的 commands/data_root.rs 中，change_binding 在目录验证和 switch_reference 写入之前检查 runtime_for_binding。调用结果经 .ok() 折叠，只有 None 映射到 RuntimeUnverified。UI store.ts 将该值显示为截图中的错误。该次读取不能区分运行资源身份核验失败、原生状态取证失败或超时。Fresh/Pending 定向测试使用随包环境，其结果不能代替本次设置页观察。

接续点为 Windows 状态来源 fetch_for_binding_at / fetch_scoped_at 及共享 runtime_for_binding 的错误传递。需从同次保存的原生证据区分错误来源；未知状态继续拒绝。当前仅归档，保留现场，清理未执行。

截图 SHA-256 为 `3A479DD6ADE24CDDC76238A52BDB7EA69106AE950C60C3EB4838A700496A8112`。
