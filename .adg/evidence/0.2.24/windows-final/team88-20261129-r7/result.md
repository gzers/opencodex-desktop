# TEAM88 Windows 独立宿主回归

accepted:false

源码 86eb5aaee7085f8ad7f3721841382fdc1ba7203a。本轮验证首个子进程已创建、启动记录尚未可见时，独立宿主能否拒绝再次创建，并验证首宿主异常退出后的行为。

    cargo +stable-x86_64-pc-windows-msvc test --locked --offline --manifest-path test/windows024-native/Cargo.toml --target x86_64-pc-windows-msvc --test process team88_suspended_image_blocks_idle_after_abrupt_host_exit -- --exact --nocapture

| 场景 | 结果 | 原始观察 |
| --- | --- | --- |
| 首宿主存活 | pass | 宿主 PID 116960 的子进程 PID 112196 保持挂起。独立宿主 PID 100760 在 43.1314 ms 拒绝创建。 |
| 首宿主异常退出 | pass | 首宿主退出码 1，后继宿主 PID 122856 在 44.7765 ms 拒绝创建。原子进程 PID 和创建时间不变。 |
| 启动副作用 | pass | 两次拒绝均无额外子进程、入口标记、监听或产品启动记录。 |
| 夹具清理 | pass | 强制清理后确认测试 PID 和夹具目录已消失。 |

Cargo 退出 0，首个失败断言无。强制夹具清理不计为正常 Stop 或 Closed。此结果覆盖跨宿主的原生镜像检查。生产 GUI／CLI 同锁联调待共享接口。

[原始日志](two-hosts-msvc-20261129T0153483809032Z.log) SHA-256 为 97a08a9fffa7017542444d094dd73cc071b1c65c151e7af626111d6cf80f1b3b。空 HOME 失败见[已有记录](../team88-20261129-r6/result.md)。
