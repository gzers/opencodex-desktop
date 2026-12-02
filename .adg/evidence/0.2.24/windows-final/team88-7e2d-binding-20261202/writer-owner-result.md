# Windows 普通桌面切根拒绝跟进

源码 a07fa21b0baf4c8d469c11ce77689799232e7c84，Windows MSVC custom-protocol 开发 EXE SHA-256 为 6799423B0864FE996A78862BDAB6B1179D5CD388201AB8A46DC398D804AE737B。内置运行包描述文件固定摘要 42539a22dde96977d7575077d3e27e4537fe2794a46c07c565a73cedb7a11a1a。测试程序保存在公共夹具 desktop-a07f.exe。

marenben 旧版 4870 在 2026-12-02T11:48:45.461Z 首次拒绝为 StorageBusy，共四次，见证据 a02d24bd99。旧日志无法还原 writer。本次移除 runtime_source 只读查询的写入占用，并在拒绝瞬间记录实际写入任务及计数。

Windows MSVC 定向测试退出 0，37 项通过，原始输出见 writer-owner-tests.log。命令为 cargo test --manifest-path apps/desktop/tauri/Cargo.toml --locked --offline --lib --target x86_64-pc-windows-msvc -- infrastructure::storage_writers::tests commands::data_root::tests commands::update::tests commands::about::query_ownership_tests modules::runtime::tests commands::runtime::tests。后两个过滤器在 Windows 没有命中用例，Windows 只读行为由下面的真实 WebView IPC 检验。cargo build --manifest-path apps/desktop/tauri/Cargo.toml --locked --offline --features custom-protocol --bin opencodex-desktop --target x86_64-pc-windows-msvc 退出 0。

15119 新隔离沙箱，PID 156840。准备阶段返回 blocked/storage_busy，日志记录 startup_bundle.rs:200 x1。52 秒后内置程序准备完成，同一进程对同一目标的保存返回 restart_required。保存后只读查询 runtime_source 返回 managed，运行来源文件读取前后 SHA-256 一致。PID 145912 重开后 runtimeActive=true，三条目标路径均通过等值断言。两次进程正常退出，退出码均为 0，PID 复查均已消失。重开探针最初在启动 Desktop 前因测试脚本路径归一化正则语法错误中止，修正后执行通过。真实进程日志、磁盘指针与两份 IPC 回执随本提交存档。

普通账户本 SHA 的设置页操作仍待回执。switch-a07f.ps1 已用 Windows PowerShell 解析验证，并核对公共与归档脚本摘要一致。普通账户继续沿用原测试安装目录，替换前备份旧 EXE，读取本次启动之后的拒绝事件。业务启停和安装器未在本轮验收。

清理时自动审批以 blocked by policy 拒绝递归删除本轮临时沙箱 team88-owner-a07f-944f1a00768b4c458c554110a4f47682。沙箱保留。marenben 原现场与其他账户 Node 保留。
