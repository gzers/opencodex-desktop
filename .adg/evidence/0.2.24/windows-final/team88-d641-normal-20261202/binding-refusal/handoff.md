# Windows 普通桌面切根被拒

accepted:false。源码 feature/024-team86-shared@d6413dad2aecd6c7c8506a0e6cb0e4493ecf223e，接续交接 fd84dd8ef。账户 marenben，目标 C:Usersmarenbencodex-desktop。

## 实机结果

原始 reset JSON 记录 session 3、程序文件核验 10 项、两处旧目录已归档，轮询结束时 bound=false。此时的 firstError=null 仅指重置脚本。随后用户提供的设置页显示旧点目录，选中的目录仍是旧点目录。切换弹窗报告「未能确认面板运行状态，暂时不能切换路径；请接入面板并重新检查后重试。」此结果未证明新根绑定；本轮未取到该点击的后端阶段。截图上的安装证据缺失也需与状态守卫分开考虑。

## 共享层阻塞请求

负责人：共享线（Mac）。commands/data_root.rs 的 change_binding 在持有 SharedRuntimeInstall::acquire() 返回的 lease 时调用 collector.refresh()。infrastructure/status_source.rs 的 fetch_inner_at 在识别受管 2.99 后通过同一 gate 的 blocks_idle 查询保护操作。state.rs 中有 lease 即返回 true；windows_official_lifecycle024.rs 的 status_with_context 在空槽时要求 !mutation_in_progress()。因此即使当前受管 HOME 已就绪且空闲，切换操作也会挡住自己的空闲证明。若程序身份尚无法解析，fetch_inner_at 可以更早返回 Unreachable；本次截图不能区分两者。

请在 change_binding 与状态采集入口接通当前操作的租约身份，或提供等效的原子复验。在持有本次切根保护期间，区分本次操作与其他写入，同时保留实例记录、端口、锁、超时和身份不明的拒绝。补 Windows 组合回归：受管 2.99 已就绪、空闲、目标空目录，真实切根路径能保存；其他操作持锁、程序身份未知或 Pending 时仍拒绝，指针不变。请回可实测源码 SHA。

## 本机 MSVC 组件验证

使用既有 d641 构建的 opencodex_desktop_lib-d9af19e5f9f2e742.exe。以下记录实跑参数与结果。未覆盖完整 change_binding 组合。

1. --exact commands::data_root::tests::only_observed_idle_runtime_allows_binding_save state::mutation_tests::lease_retains_shared_reservation_and_cancellation_until_worker_finishes --test-threads=1：退出 0，2 passed，0.02 s。
2. --exact infrastructure::windows_official_lifecycle024::tests::team88_bound_home_pid_only_blocks_idle_and_start --nocapture --test-threads=1：退出 0，1 passed，0.14 s。PID-only Status 为 Err(Unreachable)，18.9001 ms；Start 拒绝 windows024_owner_unknown，17.588 ms。去除 PID 后重新检验空槽的活动操作守卫，夹具已删除。

切换验收、正式 PATH 登记、GUI/ocx 并发、正常启停及其清理尚无本轮实机通过记录。旧失败证据与归档保留。Windows 接到修复后只复验相关项，保持 30/5/10 秒预算。
