# Windows 候选摘要校验回执

本项只验证接收工具。合成安装器未执行，真实 MSI／NSIS 待从同一新 main SHA 的 Actions 制品取得。`accepted:false`。

调用 `verify-windows-candidate.ps1 -ArtifactDirectory <Actions 解压目录> -ExpectedSourceSha <完整 main SHA>`。脚本按 `candidate.json` 核对版本、平台、源码和安装器字节数，并复算安装器及伴随 `.sig` 的 SHA-256。更新签名与 Authenticode 状态由 Actions 账本提供。

| PowerShell 合成夹具 | 结果 |
| --- | --- |
| 正常账本与两份安装器和签名 | 通过，夹具退出 0 |
| 预期源码 SHA 不符 | 拒绝 |
| 等字节数的 MSI 内容篡改 | 拒绝 |
| 伴随签名内容篡改 | 拒绝 |
| 夹具目录 | 已复核删除 |
