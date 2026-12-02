源码为 7e2d2cd35b47d60c64224d0314954a1d514cd9fd。两份 continue 回执来自 marenben 普通桌面 session 3，accepted:false。

在 save-in-settings 阶段，保存前、保存后的固定锚点 desktop/manager-location.json 均指向 C:Usersmarenben.codex-desktop。要求的目录是 C:Usersmarenbencodex-desktop。归一化路径前缀后两者仍有差异。首错为 Saved pointer does not identify requested target. 两份原始回执均经 SHA-256 核对。

源码中 switch_reference 通过 set_location 写入并读回固定锚点。此次未采集确认框选中的路径、保存动作返回值或界面错误，因此具体拒绝原因待核实。两次续接均在托盘退出及重开前结束，三路径复验待完成。失败现场保留，本次仅归档，未清理。
