## 普通账户运行来源读回

2026-12-02，以下是 marenben 在普通 PowerShell 提供的读数。带点配置根下的 desktop/manager-state/runtime.json 返回以下字段。

~~~text
schema_version   : 1
source           : managed
path             : D:\Users\marenben\WorkSpace\Test\OpenCodeX Desktop\runtime/bin/ocx-runtime.cmd
resolved_version : 2.99.0
~~~

同一账户读取 C:\Users\marenben\AppData\Local\Programs\OpenCodeX-TEAM88-7e2d\runtime\current.json 返回找不到路径。当前配置登记了 D 盘入口，C 盘候选尚无版本选择文件，符合首次激活时拒绝覆盖另一安装来源记录的条件。操作员选择的无点目标正确。本次设置切换被拒绝。全新现场的重开和三路径仍待实测，accepted 为 false。
