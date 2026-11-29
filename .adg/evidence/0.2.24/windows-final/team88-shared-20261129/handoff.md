# TEAM88 共享接口交付与 Windows 接续

状态：共享接口已交付，Windows 生产验证待完成，`accepted:false`。

源码分支 `feature/024-team86-shared`，交付 SHA `0d6f5ac29a47b72bd0df8d762385834f5544677e`，包含 Windows 已推送的原生基线 `f8bcc79ee812324581c5d6c6cf0d8bc58a82ff9d`。承接 [TEAM88 请求](../team88-20261128-r1/shared-interface-handoff.md)。macOS 已通过 Rust 格式检查、16 项端口与 Status 定向用例、严格 Clippy 和 Git 差异检查。Windows 的生产 Start 接线及实机组合验证由 Windows 继续。 同一源码 SHA 的持续集成见 [Actions 46236913613](https://github.com/gzers/opencodex-desktop/actions/runs/46236913613)。

## 共享接口与接线顺序

1. GUI 与生产 CLI IPC 使用同一 `OfficialStatusSource`。Windows 官方 2.99 Status 传入已绑定的 Desktop data root、可重复检查的安装变更门和原 5 秒截止时间。根未绑定、门缺失、变更进行中或门取锁失败时均拒绝空闲推断。保留现有 owner 判定和 `ManagedHomeIdle` 投影。
2. 保存端口以及保存／显式两条 Start 入口统一使用 `PortSettingsGuard::lock_for_start(data, home, deadline)` 协调同一目标。普通保存通过同一设置锁。原生 Start 拿锁后复核记录、运行包、进程、监听和上下文，锁等待取原 Start 截止与 3 秒锁上限中的较早者。持锁期间使用 `read()`，避免再调用内部会取同一锁的 `prepare_start`。
3. 保存端口路径先检查原已保存端口上的未知监听，再调用 `guard.plan_start()`。计划只保留候选回环侦听 socket，不改设置。可通过 `plan.port()` 获取候选端口，原生复核须能区分本次保留 socket 和外部监听。复核通过后调用 `plan.commit()`，重读修订，需要改动才原子写入并回读。提交释放 socket 以便子进程绑定，设置锁仍由调用方持有。显式端口路径使用同一设置锁，保留只读行为。
4. 调用方持锁跨过挂起进程创建，直到有另一宿主可读且能核验的正向启动事实，或能够证明本次创建的进程树已退出。覆盖创建后到事实可见前的取消、错误及宿主异常退出。OS 自动释放文件锁只证明锁已释放，子进程和监听需独立确认。创建后若无法收敛到正向事实或完整退出，后继保持未知拒绝。Start／Status／Stop 预算仍为 30／5／10 秒。

## 无法读取的 node.exe

[2dbea8902](../team88-20261129-r11/result.md) 中，普通用户对 PID 20144 单独或组合请求 `PROCESS_QUERY_LIMITED_INFORMATION` 与 `SYNCHRONIZE` 均收到 Win32 错误 5。空 HOME 的 Status 在 3,188 ms 返回 `Unreachable`。PID、文件名、会话、目录中没有记录和拒绝访问均无法排除关联。PID 20144 保持未知，不能据此开放 Start。参考 [Microsoft 进程访问权限](https://learn.microsoft.com/en-us/windows/win32/procthread/process-security-and-access-rights)。

可采纳的排除依据为稳定的 OS 进程身份，加上可独立核验的已加载可执行文件身份，并证明该文件不属于此 HOME 所有获准启动入口可能使用的受管镜像集合。匹配依赖受保护的文件身份和完整的入口约束；单独的路径字符串或对当前磁盘文件重新取哈希无法证明正在运行的镜像身份。不同账户只有在核验进程实际令牌，并证明 HOME、运行包对象权限和继承或委派句柄均切断关联时，才可作为排除依据。当前权限探针没有取得这些证据。参考 [OpenProcessToken](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-openprocesstoken)。

若普通环境持续读不到无关进程，优先评估用受保护的每 HOME 启动记录和 Windows Job Object 证明本 HOME 的进程树。Windows 支持创建时加入 Job，Chromium 也以 Job 约束子进程。采用前须证明 GUI、CLI 及任何仍可写同一 HOME 的外部或遗留入口均被覆盖，记录不可串用，宿主中断后可证明 Job 成员和后代退出，并独立核验端口监听。只要任一覆盖缺失，继续当前扫描与未知拒绝。本交付只冻结判定条件，不将外部实现视为本项目实测通过。参考 [Windows Job Objects](https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects)、[进程创建属性与 Job 列表](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute)、[Chromium Windows Sandbox](https://github.com/chromium/chromium/blob/main/docs/design/sandbox.md)。

## 定向验证合同

- 复用 [74ba3dd5d](../team88-20261129-r7/result.md) 的独立宿主挂起和异常退出证据，以及 [5d03dda62](../team88-20261129-r15/result.md) 的固定包拒绝、监听、超时、争锁和清理证据。保留原始目录与摘要，旧候选无需重跑。
- 新接线在普通用户隔离夹具和固定官方 2.99 字节上验证生产采集器。可信空 HOME 首次 Status 应在 5 秒内得到 `can_start=true`。PID-only、访问拒绝、锁竞争、变更门无法读取、未知监听或超时均保持拒绝，且无新增进程、监听或端口设置写入。PID 20144 所在环境仍读不到镜像时，分别记录真实冷启动受阻及可证明空闲的对照，不互相替代。
- 单独验证 GUI 与 CLI 两宿主争用：覆盖保存端口、显式端口及正常和异常创建路径，同一 HOME 至多一次到达创建边界。第二宿主只能在持锁期间等待或拒绝，或在锁释放后读到有效启动事实／退出证明。核对设置修订、进程身份、真实监听和夹具清理。强制清理仅记为夹具操作。
- 证据随 Windows 后继源码 SHA 回交，注明 Windows、MSVC、账户令牌和环境。双平台 CI 及 Windows 生产接线完成后再固定新候选。当前 `accepted:false`，暂不进入 W2、双 SID 或发布。
