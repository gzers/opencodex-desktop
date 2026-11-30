# TEAM88 Windows native Closed readback

Source 3c8e64ab27066e7114be10ba1021c188894f0249. Native fixture, accepted:false.

The fixture root exited with code 0. The Job contained zero active processes, both listener families were clear, and both runtime records were absent. The fixture wrote Closed(1) in 15.2359 ms. After the host exited with code 0, its successor read Closed(1) and confirmed the fixture image was idle in 47.6451 ms.

The first format check requested line breaks on a chained call. The first build used the default GNU toolchain and failed with E0463. The MSVC run passed. Both build runs have their original output and exit timing attached.

Independent cleanup found zero remaining fixture processes or listeners and verified the fixture root was absent. No forced cleanup was used. Production Stop and ordinary-desktop integration remain pending.
