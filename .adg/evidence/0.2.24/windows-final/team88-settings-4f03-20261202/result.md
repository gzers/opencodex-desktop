# Windows 设置页配置根入口验证

源码 `4f03deb3eadc38cdaf92f48e78bb76c771253c51`。打开「设置 → 安装配置 → 用户数据与配置」，可直接点「切换用户配置根」选择目录。「完整查看与复制路径」仍可查看和复制八条路径。

Windows 上六个相关 Vitest 文件共 103 项通过，前端生产构建成功。用 Edge 打开该构建，在模拟 Tauri IPC 下验证了以下行为。

- 设置页显示独立入口。取消选择目录或取消确认，保存调用均为零次。
- 确认一次产生一次保存请求。原生接口收到选择器返回的原始路径，随后页面显示待重启状态。
- 八条 Windows 路径使用反斜杠并省去扩展路径前缀，复制文本逐行匹配显示值。

[原始结果](result.json) 包含七项断言、源码 SHA 和构建入口摘要。[设置页截图](settings-root-button.png) 记录了入口位置。Edge 和临时本地 HTTP 服务在验证结束时关闭。应用的原生保存、账户 PATH 和服务启停均未被这个浏览器夹具调用。

普通账户保存并重开三个目录的结果沿用 [a07fa21 的实机回执](../team88-7e2d-binding-20261202/ordinary-a07f-save.md)。该次首次采集未取得旧进程退出码，重开后的配置根为 `C:\Users\marenben\codex-desktop`。当前提交的普通桌面首次 Status、GUI 与 PATH ocx 并发、启停耗时及 MSI／NSIS 摘要待同一 main 候选验证。

另一次本地 Windows 全量 Vitest 为 909/919。十个 WebKit 截图断言在模糊采样处得到 `normalizedStep=1`，期望 `< 0.18`。本条保留本地测试结果；对应 PR 的跨平台运行见 [Actions 46891090147](https://github.com/gzers/opencodex-desktop/actions/runs/46891090147)。
