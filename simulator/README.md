# 原始帧模拟器

在仓库根目录执行以下命令，模拟从站 1 的两个输入寄存器，再把应答交给 CLI。坏 CRC 或地址不匹配时从站静默。此测试不覆盖物理串口、电气特性和采样调度。

```sh
make cli
python3 -c 'from simulator.modbus_slave import VirtualModbusSlave as Slave; print(Slave("demo",1,input_registers={0:234,1:553}).handle_request(bytes.fromhex("01040000000271CB")).hex())' | clients/cli/target/release/senselab replay --profile demo.th.v1
```
