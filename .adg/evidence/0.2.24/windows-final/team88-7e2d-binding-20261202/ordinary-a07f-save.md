普通账户 marenben 在 session 3 使用 a07fa21b0baf4c8d469c11ce77689799232e7c84 开发构建确认了无点目录。原始回执记录 PID 124016，保存前为 C:\Users\marenben\.codex-desktop，保存后为 C:\Users\marenben\codex-desktop。

首错为退出阶段的 `Abnormal Desktop exit.`。WaitForExit 已返回，原脚本没有记录数值退出码，也未执行重开。stderr 有一条 Chromium 窗口类注销错误 1412。检查时 session 3 已无 Desktop 进程。旧退出码未知。

本机 Windows PowerShell 5.1 对照命令为 powershell.exe -NoProfile -File exit-code-probe.ps1。退出 0 和 17 的子进程通过原 Start-Process 对象都读到 null，原条件在两例都报告异常。启动后按 PID 打开并持有进程句柄的观察者分别读回 0 和 17。采集修复只涉及 PowerShell 脚本。修复后的 -ResumeSaved 使用相同账户、源码和已保存指针，重开后验证界面复制的三条路径以及对应目录。普通桌面重开结果见下方回执。

普通账户重开验证通过。回执 switch-a07f-20261202T1251009192249Z.json 对应同一源码、程序摘要和 session 3。保存时 PID 124016，重开 PID 158176。重开指针和设置页复制的配置根均为 C:\Users\marenben\codex-desktop。界面第二、三行与该根下的 desktop、opencodex\home 一致，脚本逐项确认三个目录存在。stage=paths-verified，accepted=true，firstError=null。按回执保留窗口，leftOpenPid=158176。旧进程退出码仍未知。

本项覆盖配置根切换、保存与重开读回。首次 Status 耗时、并发启停、正式安装器摘要均需单独取证。本次未修改 PATH 或执行服务启停。
