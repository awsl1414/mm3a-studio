package com.mm3a.studio.usb

/**
 * USB HID 1.11（Section 6.2.2.2）报告描述符解析摘要。
 */
data class HidDescriptorSummary(
    val valid: Boolean,
    val hasReport4b: Boolean,
    val reportIds: Set<Int>,
    val usagePages: Set<Int>,
)

/**
 * 按 USB HID 1.11 规范精确解析原始报告描述符，校验是否声明 Report ID `0x4B`。
 *
 * 与 Rust `mm3a_transport::report_descriptor_has_report_4b` 保持完全一致：
 * 严格按 Short/Long Item 长度推进游标，拒绝将其他 Item 载荷中巧合出现的 `[0x85, 0x4B]` 误判为匹配；
 * 描述符为空、被截断或格式损坏时 Fail-Closed 返回 `valid = false, hasReport4b = false`。
 */
object HidReportDescriptorParser {
    private const val LONG_ITEM_PREFIX: Int = 0xFE
    private const val ITEM_TYPE_GLOBAL: Int = 0x01
    private const val GLOBAL_TAG_USAGE_PAGE: Int = 0x00
    private const val GLOBAL_TAG_REPORT_ID: Int = 0x08

    fun hasReport4b(desc: ByteArray, length: Int = desc.size): Boolean {
        return parse(desc, length).let { it.valid && it.hasReport4b }
    }

    fun parse(desc: ByteArray, length: Int = desc.size): HidDescriptorSummary {
        if (length <= 0 || length > desc.size) {
            return HidDescriptorSummary(
                valid = false,
                hasReport4b = false,
                reportIds = emptySet(),
                usagePages = emptySet(),
            )
        }

        val reportIds = LinkedHashSet<Int>()
        val usagePages = LinkedHashSet<Int>()
        var hasReport4b = false
        var index = 0

        while (index < length) {
            val prefix = desc[index].toInt() and 0xFF
            if (prefix == LONG_ITEM_PREFIX) {
                // Long Item 结构：[0xFE, data_size, long_item_tag, data...]
                if (index + 3 > length) {
                    return invalidSummary()
                }
                val dataSize = desc[index + 1].toInt() and 0xFF
                val remaining = length - (index + 3)
                if (dataSize > remaining) {
                    return invalidSummary()
                }
                index += 3 + dataSize
                continue
            }

            val dataSize = when (prefix and 0x03) {
                0 -> 0
                1 -> 1
                2 -> 2
                else -> 4
            }
            val itemType = (prefix ushr 2) and 0x03
            val itemTag = (prefix ushr 4) and 0x0F

            val remaining = length - (index + 1)
            if (dataSize > remaining) {
                return invalidSummary()
            }

            if (itemType == ITEM_TYPE_GLOBAL && dataSize > 0) {
                var value = 0L
                for (offset in 0 until dataSize) {
                    val b = (desc[index + 1 + offset].toInt() and 0xFF).toLong()
                    value = value or (b shl (offset * 8))
                }

                when (itemTag) {
                    GLOBAL_TAG_REPORT_ID -> {
                        if (value in 0L..0xFFL) {
                            val reportId = value.toInt()
                            reportIds.add(reportId)
                            if (reportId == Mm3aUsbConstants.HID_REPORT_ID) {
                                hasReport4b = true
                            }
                        }
                    }

                    GLOBAL_TAG_USAGE_PAGE -> {
                        if (value in 0L..0xFFFFL) {
                            usagePages.add(value.toInt())
                        }
                    }
                }
            }

            index += 1 + dataSize
        }

        return HidDescriptorSummary(
            valid = true,
            hasReport4b = hasReport4b,
            reportIds = reportIds,
            usagePages = usagePages,
        )
    }

    private fun invalidSummary(): HidDescriptorSummary = HidDescriptorSummary(
        valid = false,
        hasReport4b = false,
        reportIds = emptySet(),
        usagePages = emptySet(),
    )
}
