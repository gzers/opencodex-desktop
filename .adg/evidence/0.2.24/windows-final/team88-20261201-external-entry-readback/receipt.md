# TEAM88 Windows 外部启动入口只读核对

2026-12-01（UTC+8）。源码 `4db5866c86024e68516069b9caf86c4ba29a8def`，合同 `658272d770381300c100a3282b85e2dd27efda9e`、补充 `a06b5540e5c0b3e863d20d5526afe30b446672d6`。`accepted:false`。

待证伪判断是当前测试机可见的 Windows 服务或计划任务中，存在按产品名或入口名可识别的独立创建入口。本轮用当前会话只读枚举，返回码均为 0。匹配表达式为 `(?i)opencodex|(?:^|[^a-z])ocxd?(?:[ ._-]|$)`。

| 范围 | 可见条目 | 命中 | 检索字段 |
| --- | ---: | ---: | --- |
| `Get-CimInstance Win32_Service` | 306 | 0 | Name、DisplayName、PathName |
| `Get-ScheduledTask` | 158 | 0 | TaskName、TaskPath，各 Action 的 Execute、Arguments、WorkingDirectory |

原始输出见 [SCM](raw/services.json) 和 [计划任务](raw/tasks.json)。结果仅覆盖此次可见且名称或命令匹配的注册项。官方 CLI 仍可能请求创建服务、计划任务或托盘进程，该产品路径的闭合仍依赖创建入口分流和原生实测。此结果不用于签发 `ManagedHomeIdle` 或证明无外部监督。

本轮未创建或启动服务、任务和进程，无新增测试残留。`marenben` session 3 仍为 Disconnected，普通桌面组合验收等待共享接口后执行。既有失败和对照进程保留。
