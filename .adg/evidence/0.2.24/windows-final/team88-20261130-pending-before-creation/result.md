# TEAM88 Windows 登记后创建前中断

2026-11-30，`accepted:false`。待证伪判断是宿主在持久写入 `Pending(1)` 后、创建进程前异常退出时，后继可能仅凭镜像和运行记录缺席而重新启动。

源码已推送 `feature/024-team86-shared@9ffd84e5e0b504779a22a1e0ffa9e2ba3e8f4fb4`。原始运行记录所列文件 blob 与提交只差一处 rustfmt 换行，断言及行为一致。生产原生登记代码未变。测试使用 `15119` 的 session 2 与全新 Profile 子目录，实测为 MSVC 独立宿主回归。

- 父进程先观察到 `Fresh`。首宿主在 28.0764 ms 内持久写入 `Pending(1)`，未进入进程创建便以 73 退出。
- 后继在 0.8741 ms 内返回 `PermissionDenied: unresolved registration`，回读仍为 `Pending(1)`。选定夹具镜像空闲，`ocx.pid` 与 `runtime-port.json` 均缺席。
- Cargo 退出码 0，1 项通过，首个失败断言无。原始命令及耗时见 run.json。宿主进程与测试进程均已退出，夹具目录已删除。强制清理未发生。

普通用户生产首次 Status、真实 GUI／PATH ocx 并发、端口精确回退和正常启停待共享接线后验收。
