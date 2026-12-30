package com.mm3a.studio.usb

/**
 * 与 `crates/mm3a-protocol/src/constants.rs` 对齐的 USB HID `0x4B` 协议常量唯一映射表。
 * 适用于水月雨 MOONDROP MM3A（MD-SP-007，VID 0x35D8 / PID 0x012E）。
 */
object Mm3aUsbConstants {
    /** USB 厂商 ID（十进制 13784）。 */
    const val USB_VID: Int = 0x35D8

    /** USB 产品 ID（十进制 302）。 */
    const val USB_PID: Int = 0x012E

    /** 暴露 `0x4B` 报告的厂商自定义 HID Usage Page。 */
    const val HID_USAGE_PAGE: Int = 0x008C

    /** 固件唯一接受的 USB HID Report ID（`0x54` 会被固件直接丢弃）。 */
    const val HID_REPORT_ID: Int = 0x4B

    /** 固定 64 字节中断 HID 报告长度（含首字节 `0x4B`）。 */
    const val HID_REPORT_LEN: Int = 64

    /** `[report_id, op, cmd, len]` 固定头部长度。 */
    const val HID_HEADER_LEN: Int = 4

    /** 单帧最大载荷长度（64 - 4 = 60 B）。 */
    const val HID_MAX_PAYLOAD_LEN: Int = HID_REPORT_LEN - HID_HEADER_LEN

    /** HID 操作码：主机写入。 */
    const val HID_OP_WRITE: Int = 0x01

    /** HID 操作码：主机发起读取或设备返回读取响应。 */
    const val HID_OP_READ: Int = 0x80

    /** 每次 GET 前最多排空的陈旧中断输入报告数量（ADR-007）。 */
    const val HID_STALE_DRAIN_LIMIT: Int = 64

    /** 永久禁止的 USB HID 有线刷机命令号（单 Bank XCOD 变砖风险，勘误 E-15）。 */
    const val HID_CMD_FORBIDDEN_USB_OTA: Int = 0x3A

    /** 原厂清蓝牙配对并立即关机命令号（勘误 E-11，禁止经通用写入接口旁路）。 */
    const val HID_CMD_BT_CLEAR_POWEROFF: Int = 0x05

    /** 原厂 `HID 0x05` 固定载荷字节。 */
    const val HID_BT_CLEAR_POWEROFF_PAYLOAD: Int = 0x04

    /** USB HID 1.11 报告描述符最大读取缓冲（4 KiB）。 */
    const val HID_MAX_REPORT_DESCRIPTOR_LEN: Int = 4_096

    /** USB HID 1.11 Section 7.1.1：GET_DESCRIPTOR 标准接口控制请求参数。 */
    const val USB_REQ_TYPE_GET_IFACE_DESCRIPTOR: Int = 0x81
    const val USB_REQ_GET_DESCRIPTOR: Int = 0x06
    const val USB_DESCRIPTOR_TYPE_HID_REPORT_WVALUE: Int = 0x2200

    /** 原厂 `HID 0x2C` 硬编码占位序列号（勘误 E-09，禁止用于多机区分）。 */
    const val STOCK_PLACEHOLDER_SN: String = "SN1234567890"
    const val STOCK_PLACEHOLDER_SKU: String = "SKU001"
    const val STOCK_GAIA_PLACEHOLDER_SN: String = "1234567890"

    /** Android 显式 USB 授权广播 Action（须搭配 `setPackage` 以满足 Android 14+ `FLAG_MUTABLE` 要求）。 */
    const val ACTION_USB_PERMISSION: String = "com.mm3a.studio.USB_PERMISSION"

    /**
     * 排空陈旧报告时的单次短超时（毫秒）。
     * Android `UsbDeviceConnection.bulkTransfer` 的 `timeout = 0` 表示无限阻塞，绝不能用于排空。
     */
    const val DRAIN_READ_TIMEOUT_MS: Int = 10

    /** 默认控制传输与中断读写超时（毫秒）。 */
    const val DEFAULT_CONTROL_TIMEOUT_MS: Int = 1_000
    const val DEFAULT_IO_TIMEOUT_MS: Int = 1_000

    /** 判断序列号是否为原厂占位符（勘误 E-09）。 */
    fun isPlaceholderSerial(serial: String?): Boolean {
        if (serial.isNullOrBlank()) return false
        val trimmed = serial.trim()
        return trimmed.equals(STOCK_PLACEHOLDER_SN, ignoreCase = true) ||
            trimmed.equals(STOCK_PLACEHOLDER_SKU, ignoreCase = true) ||
            trimmed.equals(STOCK_GAIA_PLACEHOLDER_SN, ignoreCase = true)
    }
}
