# 设备管理协议

[proto3 模式](proto/senselab_v1.proto) 描述 v1 管理消息。[板型能力表](capabilities/) 用于离线检查，现场以设备 hello、capabilities 和 describe 返回的版本、权限和就绪状态为准。
实际 USB 传输与客户端支持的操作见 [USB 客户端](../clients/cli/src/usb.rs)。先查询身份和启动号，再发出带版本约束的变更请求。超时后先查设备状态，避免重复执行。
