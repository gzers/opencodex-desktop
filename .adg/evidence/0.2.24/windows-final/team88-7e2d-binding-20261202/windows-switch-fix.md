# Windows 设置页切换用户配置根

2026-12-02，Windows，15119 的 session 2，单用户隔离沙箱。源码 4870afacdae18b16707d72fed36f6bab0ff486b7，基线 7e2d2cd35b47d60c64224d0314954a1d514cd9fd。

待证伪判断：同一个空目标在本地准备期间可能被拒绝，准备就绪后可以通过；切换确认需要反映当前阻塞条件，持久化与下一进程的实际绑定需要分别核对。

| 场景 | 实测结果 |
| --- | --- |
| 基线，准备前后对照 | 同一进程 PID 155216，同一 selected 目标。准备期间原生 IPC 返回 blocked/running，准备后返回 restart_required。首次实例按身份强制清理。重开 125252 读回 runtimeActive=true 和三条目标路径。两次操作为真实 WebView IPC。 |
| 新源码，缺构建输入的首轮 | 第一次本地开发构建未嵌入资源摘要。实际返回 runtime_unverified 且日志记录 RuntimeUnverified。退出测试实例后按固定清单摘要重新构建。 |
| 新源码，准备中 | PID 68652，真实 runtime_preparation_status 为 extracting。同一目标直接调用 switch_data_root 返回 blocked/storage_busy，原生日志同步记录 StorageBusy。 |
| 新源码，设置页确认 | 使用 Windows 原生目录选择器选择沙箱空目录 selected。准备完成后，真实设置页确认按钮可用。点击一次，1.2 秒采样时对话框仍在；随后关闭，磁盘指针已指向 selected。退出前 runtimeActive=false，当前进程仍使用原目录。 |
| 新源码，重开 | 通过进程插件退出 68652 后，以同一沙箱启动 142572。runtimeActive=true，实际配置根、Desktop 数据与 OpenCodex HOME 分别等于 selected、selected\desktop、selected\opencodex\home。三项完整路径均做等值断言。 |
| 测试与构建 | Windows Rust 数据根定向测试 12/12，前端定向 50/50。前端首次 49/50，首错为 data-root.test.ts:256 的断言仍期待旧的合并提示。更新断言后通过。npm run build（含 vue-tsc）及 Windows MSVC custom-protocol 开发构建均退出 0。 |
| 进程清理 | 五个测试 PID 均已退出，两端本地测试监听均已消失。基线第一次退出为强制清理，其余测试实例使用进程插件退出。本次没有业务 Start/Stop。普通账户原现场与跨会话 Node 保留。 |

本地验证程序 SHA-256 为 C79FB902B4EE9665DEB982CBB8A3F5ADFA0C4F0FAB020761C3F5A0F2D67AB35E，使用原候选固定运行包清单 42539a22dde96977d7575077d3e27e4537fe2794a46c07c565a73cedb7a11a1a。该程序是 Windows 开发构建。普通账户 marenben 在已记录旧版本上的最终点击缺少逐次原生日志，其拒绝原因仍未证实。该账户的新构建验收及安装器验收待后续候选。

原始回执在同目录。baseline 文件记录旧版日志、磁盘及重开读回；fix 文件记录新构建的准备阶段、拒绝、实际设置页点击、指针、重开和清理。日志为筛出的原始事件行。
修复版临时沙箱目录仍保留，包含本地程序和原始日志。对该目录的递归删除操作被自动审批以 blocked by policy 拒绝。
