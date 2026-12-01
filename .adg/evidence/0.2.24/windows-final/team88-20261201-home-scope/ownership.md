# TEAM88 本轮接线归属

共享接线由本轮获授权的共享实现方提交。apps/desktop/tauri/src/bin/ocx.rs 仅负责在 PATH 入口传递原始单调时钟起点，IPC 调用共用同一预算。apps/desktop/tauri/src/commands/windows_lifecycle024.rs 由本轮 Windows 原生实现方负责，显式 Restart 的替换与普通 Start 使用同一受管 HOME 端口设置。其它平台不改。

固定 2.99.0 以外的通用 GUI runner 和 Status 由共享层维护。若后续候选支持在该 HOME 选择不同版本，共享层须先核对 commands/mod.rs::execute_lifecycle 与 infrastructure/status_source.rs 的 managed 分支，防止通过未登记的 runner 激活同一个 HOME。本轮固定原包证据不能外推至其它版本。
