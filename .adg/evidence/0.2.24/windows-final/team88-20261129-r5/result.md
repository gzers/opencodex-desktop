# TEAM88 Windows 镜像身份查询拒绝回归

accepted:false

代码 b6c8f99b53aaec9ebd8c89bc79cf3ecfa06c36dc。实测使用该提交中的测试文件，运行前 HEAD 为 aaffc93465416bb6b06011aa8f3321d58a2a6136。运行账户 15119，session 2。

待证伪判断为根外同名候选的镜像可以核验时可证明空闲，查询同一进程遭真实 Win32 拒绝时必须保持未知。夹具是本次自建的挂起进程。

    cargo +stable-x86_64-pc-windows-msvc test --locked --offline --manifest-path test/windows024-native/Cargo.toml --target x86_64-pc-windows-msvc --test process team88_unqueryable_same_name_blocks_idle -- --exact --nocapture

Cargo 退出 0，1 项通过，无失败断言。Native require_images_idle 在 33.1553 ms 返回 Win32 5（PermissionDenied）。夹具保持挂起，无入口标记和监听。该用例覆盖空闲判定的原生边界，生产 GUI／CLI 同锁路径待联调。

以保留 Job 强制清理本轮 PID 100760。核验退出码 242、清理后重新证明空闲、两个夹具目录已删除。此为夹具清理，生产 Stop／Closed 未观测。

已绑定空 HOME 的正向检查沿用上轮失败。Status 在 2104 ms 返回 Err(Unreachable)，Cargo 退出 101，首断言 bound empty HOME did not prove idle: Err(Unreachable)。首错为查询 node.exe PID 20144 时 OpenProcess 返回 Win32 5。参见 ../team88-20261128-r1/bound-empty-home-msvc-native-idle-r4.log。

原始文件 SHA-256

- native-image-query-denied-msvc.log 7a85e8aa5663716f94c928b967bf1ff9282668dfe1ea108fc5745b465cdb7a4c
- native-image-query-denied-result.json 45a17c80dc890ed1315319e881fa4eb1bc1a5a00a7770de28536bdad98be1c13
