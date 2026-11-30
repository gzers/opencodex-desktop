# TEAM88 Windows 面板返回 202 后直接父进程退出

2026-11-30。`accepted:false`。源码基线 `4b350199a4eb20794d977aad84f6fb1e491fe414`，合同 `658272d770381300c100a3282b85e2dd27efda9e`，写集修订 `510c5bc4f11295126a2a313bcfbfa6885ef80024`。固定官方包基线见证据提交 `b72384a9bd5110467932f58cdcd8f9c4ad6c2f8a`。

待证伪判断是：受监督面板已经接受重启请求且 Node 和 Bun 均存活时，结束直接 Node 父进程后仍会出现健康替代实例。试验使用同一套官方 2.99.0 文件、无凭据隔离 HOME、回环端口，以及禁止 breakaway 的 Job。用进程句柄确认触发时的原进程身份；只有收到 HTTP 202 且原 Node 和 Bun 仍存活才结束夹具 Node。

| 对象 | SHA-256 |
| --- | --- |
| 完整 Windows 运行包 | `14ef6025a9554e9b37ae2bce0c32d6206a4f82ccacb3d07ade20d5e3adaacba7` |
| 内含 npm 2.99.0 归档 | `b920ba0214a046e3c6a73447933ea467d52368d1eefb300e274394247414259c` |

在已创建的空隔离目录运行以下探针，r2 退出码为 `0`。首个失败发生在 r1 生成探针时，`SyntaxError: unterminated string literal`，退出码 `1`，未启动官方进程。原重启基线的首错 `panel request returned None` 保留在原提交。

```powershell
& 'D:/Software/Develop/PyEnv-Win/versions/3.12.10/python.exe' '<本证据目录>/probe.py' 'C:/Users/15119/ocx-team88-restart-post202-20261130-r2' 'panel-direct-gone-after-202'
```

| 检查 | 结果 |
| --- | --- |
| 原父子链 | Python 157416 → Node 63068 → Bun 145376。Node、Bun 均在 Job 内。原 Bun 健康接口返回 200。 |
| 面板触发 | 探针开始后 10,437 ms 收到 HTTP 202。两个原进程句柄均返回 `258`（仍未退出）。 |
| 原进程退出 | 10,453 ms 读到 Node 夹具强制退出码 242。10,500 ms 读到 Bun 退出码 0，目标监听已空。 |
| 替代实例 | 触发后 2,157 ms 读回 Job 活跃数 0，采样未见替代监听或健康替代实例。Job 累计进程数从 263 增至 266，可能存在短命子进程，无法据此断定 Bun 执行了哪个分支。 |
| 独立清理复查 | 记录的 3 个 PID 均不在，55208 和 55308 无监听。r1 空目录已清理，r2 隔离 HOME 完整保留。 |

r2 留有 `ocx.pid`、`runtime-port.json` 和 `serving-runtimes.json`。本轮为强制夹具父进程退出，正常 Stop／Closed 仍待生产验收。原始时间线、运行输出、生成首错及清理结果均在本目录。普通账户和跨会话 Node 保留。本批只提交证据。
