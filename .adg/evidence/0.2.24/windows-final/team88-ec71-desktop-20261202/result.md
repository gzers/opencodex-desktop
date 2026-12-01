# TEAM88 Windows 普通桌面验收准备

源码 `ec71fa48074b62bc91f2407a92eebe7bb9fbfd20`，交接 `7e990e36b3`。accepted:false。

| 项目 | 本轮结果 |
|---|---|
| UI、MSVC Desktop、ocx、ocxd 构建 | pass，构建日志与十个程序文件的 SHA-256 见本目录 |
| 真实普通桌面 Fresh 首次 Status | blocked，marenben 会话 3 断开，尚无耗时 |
| 同 HOME 的 Pending(1) 再查 Status | blocked，等待同一桌面的 Fresh 前提 |
| 真实 GUI 与已登记 PATH ocx 并发 | blocked，等待独立正常模式 HOME 证明空闲及真实 PATH 登记 |
| Start／Status／Stop、服务 PID、端口、创建次数 | 未执行，预算 30／5／10 秒 |
| 清理 | 已逐文件核对并移除构建时暂存的四个运行包输入。Public 入口保留待测。本轮未执行用户 PATH 登记，尚无普通账户 PATH 回读或夹具清理回执。 |

本轮在开发账户执行入口，按身份保护预期退出 1，未创建普通用户测试目录。普通桌面无产品首错。跨账户 Node 的 PID 与会话见 preflight.json。既有原生回执沿用交接引用。

普通桌面运行 run-team88.ps1。脚本以真实 WebView 的首次 Status 请求和回执、同一时钟的按钮采样计时。Fresh 通过后，在端口锁内将同一 HOME 原生登记推进 Pending(1)，通过概览刷新再测未知和禁启。记录失败时保留原始目录。第三项单独用正常模式和真实终端入口验收。