# 普通账户切根失败时的运行来源

2026-12-02，marenben 从当前配置根 desktop/logs/app.log 提供以下筛选结果。原日志时间为 UTC。本回执沿用 accepted:false。

~~~text
2026-12-02T03:33:22.068Z [manager] startup version=0.2.24 commit=d6413dad2aecd6c7c8506a0e6cb0e4493ecf223e
2026-12-02T03:37:50.887Z [manager] integrated runtime provisioned and verified
2026-12-02T07:06:37.422Z [manager] startup version=0.2.24 commit=7e2d2cd35b47d60c64224d0314954a1d514cd9fd
2026-12-02T07:09:11.806Z [manager] integrated runtime provisioning failed; original retained: managed runtime operation failed: runtime_activation_unconfirmed; 本机运行来源记录不属于当前版本，未覆盖
2026-12-02T07:52:27.089Z [manager] startup version=0.2.24 commit=f4d3108363375a974328a2a009553fd8629e8bb4
2026-12-02T08:05:45.263Z [manager] startup version=0.2.24 commit=7e2d2cd35b47d60c64224d0314954a1d514cd9fd
2026-12-02T08:05:45.278Z [manager] integrated runtime provisioning not started; operation or installation state requires review
~~~

候选的第一个可定位的环境错误来自 program_activation.rs 的 Mutation::prepare。它先验证候选镜像，再比对当前 desktop/manager-state/runtime.json 的结构版本及 record_matches。已有选择时要求来源类型、入口路径和运行包版本匹配；首次激活时要求旧记录为 unresolved 且路径和版本为空。本条日志不能判定具体字段，也没有将记录归属到某一个旧构建。

第二次启动由 lib.rs 记录 startup_bundle::start 返回错误。此通用消息未标识具体准入检查。设置页记录的是另一项检查返回 runtime_unverified；当前证据支持环境激活失败的判断，不能据此认定两次检查返回同一个底层错误。切根和重开三路径尚未通过。下一步只读核对运行来源摘要与当前安装根的 runtime/current.json。
