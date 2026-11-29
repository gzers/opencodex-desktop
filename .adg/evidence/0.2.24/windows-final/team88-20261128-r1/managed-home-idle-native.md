# TEAM88 Windows 原生空闲定向结果

accepted:false

代码 adec656446f82d9174c56654644df00934644f07，基于共享 d4d5c07a56b7610e0de0ecde907d2f09a2680114。此前单轮诊断见 4a899f874d43022cf194e0b9adb4c66984819aa9。以下为 MSVC 测试，生产 GUI 和 CLI 尚未接入新的证明入口。

待证伪判断为全新已绑定 HOME 在 5 秒内能得到 can_start=true，且设置锁竞争、未知双栈监听和截止时间已过均拒绝。

| 测项 | 结果 | 首错或观察 |
| --- | --- | --- |
| 全新已绑定 HOME，r4 | fail | 2,104 ms 返回 Unreachable，can_start=false。首个断言为 bound empty HOME did not prove idle: Err(Unreachable)。首个原生错误为 OpenProcess(node.exe, 20144) 错误 5，拒绝访问。Cargo 101。 |
| 全新已绑定 HOME，r3 | fail | 同名 bun.exe 观察被严格的单硬链接文件检查拒绝。Cargo 101。r4 只允许对多硬链接普通文件进行观察对比，仍须证明镜像位于所选程序树之外且文件 ID 与受管镜像不同。 |
| 真实设置锁、IPv4／IPv6 未知监听、已过截止时间 | pass | 新增原生 Status 用例。锁竞争时未写设置，监听场景的原设置字节与端点保持一致，未创建 HOME 记录或进程内 Owner。 |
| PID-only 与端口锁下的现有 Start 回归 | pass | 旧入口拒绝，并断言未发布端口设置。生产 GUI／CLI 统一入口和完整无副作用断言待联调。 |
| 独立宿主并发、首宿主异常退出、正常启停 | blocked | 等待共享 Status 上下文、同一设置锁内的选端口与写入接口，以及跨宿主可读启动事实的交接。 |

完整 MSVC 生命周期过滤器退出 0，8 通过、5 跳过。执行前加载 test/windows024-native/msvc-env.ps1。两条实际 Cargo 命令如下。

    cargo +stable-x86_64-pc-windows-msvc test --locked --manifest-path apps/desktop/tauri/Cargo.toml --target x86_64-pc-windows-msvc --lib team88_bound_empty_home_status_can_start_within_five_seconds -- --ignored --nocapture
    cargo.exe +stable-x86_64-pc-windows-msvc test --locked --offline --manifest-path apps/desktop/tauri/Cargo.toml --target x86_64-pc-windows-msvc --lib infrastructure::windows_official_lifecycle024::tests -- --test-threads=1 --nocapture

只读复核为调用账户 15119、SID 尾号 1001、session 2。PID 20144 是 session 1 的 node.exe，创建时间 2026-11-24T16:34:53.188308+08:00。仅请求 PROCESS_QUERY_LIMITED_INFORMATION 以及加 PROCESS_SYNCHRONIZE 均返回 5。CIM 未给出镜像路径，GetOwnerSid 返回 2。会话差异不足以证明目标与当前受管 HOME 无关，保持拒绝。该实测没有使用 marenben 的普通桌面。后续需使用能够排除未结启动的正向、跨宿主事实，且维持访问拒绝和未知语义。

r3、r4 日志均记录夹具删除。原生拒绝用例的 fixture.close() 成功。复核 15119 Profile 未发现 ocxd024-team88-* 残留。相关旧失败证据原样保留，未再次运行旧候选程序。测试只复用固定运行归档。MSI／NSIS、W2、双 SID 和发布均未执行。

## 原日志 SHA-256

- bound-empty-home-msvc-native-idle-r3.log aa0af5e53bfd8de1aabcf4c650b36401cbe3b04096a3416e4f0a7d040368a4a5
- bound-empty-home-msvc-native-idle-r4.log e6ab3f52031e46134860038661373d375899b33e2e99cabcfad60111ed52bddb
- native-refusal-msvc-r1.log d72dae154705fd02f8f725c2325c28f0a88404085ce7fb06d5d836a39b9203ab

## 原生验证夹具编译

MSVC cargo check --locked --offline --manifest-path test/windows024-native/Cargo.toml --target x86_64-pc-windows-msvc --tests 退出 0。该检查只编译夹具与测试，不运行双 SID 或实机生命周期场景。
