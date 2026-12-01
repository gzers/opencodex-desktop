# TEAM88 Windows 创建失败回退

源码 0f9ca5f76e83a9017840b2cf6dad5f5c62a812d5，accepted:false。Windows MSVC 定向测试使用当前开发账户 15119。

- registration.txt 记录登记 7/7，通过。宿主退出码 73，后继在 692.1µs 拒绝未完成的登记。回退失败保留 Pending。
- bad-image.txt 记录真实 CreateProcessW 返回 216，1/1 通过，读回 RolledBack(1)，自有目录清理成功。
- 普通账户真实 Desktop、GUI 与 PATH 并发和同源安装器验收留待后续候选。上述两个日志分别记录测试名和实际运行的二进制。
