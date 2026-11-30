# TEAM88 Windows 入 Job 后、Resume 前中断

源码 b1dd599e6695e00bd14fe59c8144cf62917eb2d3，运行源码 blob e60c8260630652ffe45ae4253657934031de90b4。2026-11-30，在 15119 的 session 2 运行独立 MSVC 原生夹具。

待证伪判断：宿主在子进程已挂起入 Job、尚未 Resume 时退出，后继可能把锁释放当作空闲。实际宿主在 11.6289 ms 内核实挂起子进程并以 73 退出。子进程未执行用户代码。后继在夹具清理前后分别于 0.5498 ms 和 0.5095 ms 返回 PermissionDenied: unresolved registration。Pending(1) 保持，无运行记录或夹具监听。

同批 Resume 后宿主中断回归通过。Cargo 退出 0，2 passed，首个失败断言无。采集包装器在 GBK 控制台回显 UTF-8 微秒符号时退出 1。Cargo 退出码和两个原始流此前已落盘，直接读取原件完成复核。

基于 PID 和创建时间复验后的原句柄清理挂起子进程，夹具退出码 242。五个 PID 与两个目录均查无残留。该清理不计产品 Stop 或 Closed。本轮为原生夹具证据，普通账户生产验收尚待共享接线。accepted:false。
