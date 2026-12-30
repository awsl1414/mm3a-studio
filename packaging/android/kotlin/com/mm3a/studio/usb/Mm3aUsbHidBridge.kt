package com.mm3a.studio.usb

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.usb.UsbConstants
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbDeviceConnection
import android.hardware.usb.UsbEndpoint
import android.hardware.usb.UsbInterface
import android.hardware.usb.UsbManager
import android.os.Build
import java.io.Closeable
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.withLock

/**
 * 经 `VID 0x35D8 / PID 0x012E`、HID Report Descriptor `0x4B` 与物理路径校验后的设备快照。
 */
data class Mm3aUsbIdentity(
    val deviceName: String,
    val vendorId: Int,
    val productId: Int,
    val interfaceNumber: Int,
    val hasReport4b: Boolean,
    val usagePages: Set<Int>,
    val sanitizedSerial: String?,
    val productName: String?,
)

/**
 * 强类型桥接错误码，对应 Rust `TransportError` / `ProtocolError` / `IdentityRejection`。
 */
sealed class Mm3aUsbError(val code: String, val detail: String) {
    class DeviceNotFound(detail: String) : Mm3aUsbError("DEVICE_NOT_FOUND", detail)
    class VidPidMismatch(val actualVid: Int, val actualPid: Int) :
        Mm3aUsbError(
            "USB_VID_PID_MISMATCH",
            "Expected 0x35D8:0x012E, got 0x${actualVid.toString(16).uppercase()}:0x${actualPid.toString(16).uppercase()}",
        )

    class PermissionDenied(detail: String) : Mm3aUsbError("USB_PERMISSION_DENIED", detail)
    class OpenFailed(detail: String) : Mm3aUsbError("USB_OPEN_FAILED", detail)
    class MissingHidInterface(detail: String) : Mm3aUsbError("MISSING_HID_INTERFACE", detail)
    class MissingReport4b(detail: String) : Mm3aUsbError("MISSING_REPORT_4B", detail)
    class InvalidFrame(detail: String) : Mm3aUsbError("INVALID_HID_FRAME", detail)
    class ForbiddenCommand(val cmd: Int, detail: String) :
        Mm3aUsbError("FORBIDDEN_COMMAND", "cmd=0x${cmd.toString(16).uppercase()}: $detail")

    class CommandCollision(val expectedCmd: Int, val actualCmd: Int) :
        Mm3aUsbError(
            "HID_COMMAND_COLLISION",
            "Expected cmd=0x${expectedCmd.toString(16).uppercase()}, got 0x${actualCmd.toString(16).uppercase()}",
        )

    class IoError(detail: String) : Mm3aUsbError("USB_IO_ERROR", detail)
    class Timeout(detail: String) : Mm3aUsbError("USB_TIMEOUT", detail)
    class NotConnected(detail: String) : Mm3aUsbError("NOT_CONNECTED", detail)
}

sealed class Mm3aUsbResult<out T> {
    data class Ok<T>(val value: T) : Mm3aUsbResult<T>()
    data class Err(val error: Mm3aUsbError) : Mm3aUsbResult<Nothing>()
}

private data class ActiveSession(
    val device: UsbDevice,
    val connection: UsbDeviceConnection,
    val hidInterface: UsbInterface,
    val inEndpoint: UsbEndpoint,
    val outEndpoint: UsbEndpoint,
    val identity: Mm3aUsbIdentity,
)

/**
 * Android `UsbManager` USB OTG HID `0x4B` 原生传输桥接。
 *
 * 严格遵循 ADR-007 与 E-09/E-11/E-15 安全红线：
 * 1. 仅匹配 `VID 0x35D8 / PID 0x012E`，禁止仅凭设备名放行；
 * 2. 打开连接后必须经标准 GET_DESCRIPTOR 读取报告描述符，并由 [HidReportDescriptorParser]
 *    精确校验声明了 Report ID `0x4B`（Fail-Closed）；
 * 3. 单拥有者 [ReentrantLock] 串行执行所有中断 I/O；每次 GET 前执行最多 64 次短超时排空读；
 * 4. 固定 64 字节中断 OUT/IN 收发，严格拦截 `HID 0x3A` 与未授权 `HID 0x05` 原始旁路；
 * 5. 拒绝使用原厂占位序列号（勘误 E-09）区分多台设备。
 */
class Mm3aUsbHidBridge(
    private val context: Context,
) : Closeable {
    private val usbManager: UsbManager? =
        context.getSystemService(Context.USB_SERVICE) as? UsbManager

    private val ioLock = ReentrantLock()
    private var activeSession: ActiveSession? = null
    private var permissionReceiver: BroadcastReceiver? = null

    /**
     * 枚举当前已连接的候选 MM3A USB 设备（仅按 `VID:PID` 精确匹配）。
     */
    fun findCandidateDevices(): List<UsbDevice> {
        val manager = usbManager ?: return emptyList()
        return manager.deviceList.values.filter { device ->
            device.vendorId == Mm3aUsbConstants.USB_VID &&
                device.productId == Mm3aUsbConstants.USB_PID
        }
    }

    fun hasPermission(device: UsbDevice): Boolean {
        val manager = usbManager ?: return false
        return manager.hasPermission(device)
    }

    /**
     * 发起 Android USB Host 授权请求。
     * Android 14+（API 34+）要求 `FLAG_MUTABLE` PendingIntent 必须使用显式包名 Intent。
     */
    fun requestPermission(
        device: UsbDevice,
        onResult: (Mm3aUsbResult<UsbDevice>) -> Unit,
    ) {
        val manager = usbManager
        if (manager == null) {
            onResult(Mm3aUsbResult.Err(Mm3aUsbError.OpenFailed("UsbManager service unavailable")))
            return
        }
        if (device.vendorId != Mm3aUsbConstants.USB_VID ||
            device.productId != Mm3aUsbConstants.USB_PID
        ) {
            onResult(
                Mm3aUsbResult.Err(
                    Mm3aUsbError.VidPidMismatch(device.vendorId, device.productId),
                ),
            )
            return
        }
        if (manager.hasPermission(device)) {
            onResult(Mm3aUsbResult.Ok(device))
            return
        }

        unregisterPermissionReceiver()

        val receiver = object : BroadcastReceiver() {
            override fun onReceive(recvContext: Context, intent: Intent) {
                if (intent.action != Mm3aUsbConstants.ACTION_USB_PERMISSION) return
                val targetDevice = extractUsbDevice(intent)
                val granted = intent.getBooleanExtra(UsbManager.EXTRA_PERMISSION_GRANTED, false)
                if (targetDevice != null && targetDevice.deviceName != device.deviceName) {
                    return
                }
                unregisterPermissionReceiver()
                if (granted && targetDevice != null) {
                    onResult(Mm3aUsbResult.Ok(targetDevice))
                } else {
                    onResult(
                        Mm3aUsbResult.Err(
                            Mm3aUsbError.PermissionDenied("User denied USB access for ${device.deviceName}"),
                        ),
                    )
                }
            }
        }

        permissionReceiver = receiver
        val filter = IntentFilter(Mm3aUsbConstants.ACTION_USB_PERMISSION)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            context.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            context.registerReceiver(receiver, filter)
        }

        val permissionIntent = Intent(Mm3aUsbConstants.ACTION_USB_PERMISSION).apply {
            setPackage(context.packageName)
        }
        val flags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE
        } else {
            PendingIntent.FLAG_UPDATE_CURRENT
        }
        val pendingIntent = PendingIntent.getBroadcast(context, 0, permissionIntent, flags)
        manager.requestPermission(device, pendingIntent)
    }

    /**
     * 打开已获授权的 MM3A USB 设备，强制校验 Report Descriptor `0x4B` 与中断端点后建立独占会话。
     */
    fun open(
        device: UsbDevice,
        controlTimeoutMs: Int = Mm3aUsbConstants.DEFAULT_CONTROL_TIMEOUT_MS,
    ): Mm3aUsbResult<Mm3aUsbIdentity> = ioLock.withLock {
        val manager = usbManager
            ?: return@withLock Mm3aUsbResult.Err(
                Mm3aUsbError.OpenFailed("UsbManager service unavailable"),
            )

        if (device.vendorId != Mm3aUsbConstants.USB_VID ||
            device.productId != Mm3aUsbConstants.USB_PID
        ) {
            return@withLock Mm3aUsbResult.Err(
                Mm3aUsbError.VidPidMismatch(device.vendorId, device.productId),
            )
        }

        if (!manager.hasPermission(device)) {
            return@withLock Mm3aUsbResult.Err(
                Mm3aUsbError.PermissionDenied("Missing UsbManager permission for ${device.deviceName}"),
            )
        }

        if (device.deviceName.isBlank()) {
            return@withLock Mm3aUsbResult.Err(
                Mm3aUsbError.OpenFailed("USB device path is empty (Fail-Closed)"),
            )
        }

        closeSessionLocked()

        val connection = manager.openDevice(device)
            ?: return@withLock Mm3aUsbResult.Err(
                Mm3aUsbError.OpenFailed("UsbManager.openDevice returned null for ${device.deviceName}"),
            )

        val candidates = findHidInterruptInterfaces(device)
        if (candidates.isEmpty()) {
            connection.close()
            return@withLock Mm3aUsbResult.Err(
                Mm3aUsbError.MissingHidInterface("No HID interface with Interrupt IN+OUT endpoints found"),
            )
        }

        for ((hidInterface, inEp, outEp) in candidates) {
            if (!connection.claimInterface(hidInterface, true)) {
                continue
            }

            val descriptorBuf = ByteArray(Mm3aUsbConstants.HID_MAX_REPORT_DESCRIPTOR_LEN)
            val descriptorLen = connection.controlTransfer(
                Mm3aUsbConstants.USB_REQ_TYPE_GET_IFACE_DESCRIPTOR,
                Mm3aUsbConstants.USB_REQ_GET_DESCRIPTOR,
                Mm3aUsbConstants.USB_DESCRIPTOR_TYPE_HID_REPORT_WVALUE,
                hidInterface.id,
                descriptorBuf,
                descriptorBuf.size,
                controlTimeoutMs,
            )

            val summary = if (descriptorLen > 0) {
                HidReportDescriptorParser.parse(descriptorBuf, descriptorLen)
            } else {
                HidDescriptorSummary(
                    valid = false,
                    hasReport4b = false,
                    reportIds = emptySet(),
                    usagePages = emptySet(),
                )
            }

            if (summary.valid && summary.hasReport4b) {
                val rawSerial = readSafeSerial(connection, device)
                val sanitizedSerial = if (Mm3aUsbConstants.isPlaceholderSerial(rawSerial)) {
                    null
                } else {
                    rawSerial?.trim()?.takeIf { it.isNotEmpty() }
                }
                val identity = Mm3aUsbIdentity(
                    deviceName = device.deviceName,
                    vendorId = device.vendorId,
                    productId = device.productId,
                    interfaceNumber = hidInterface.id,
                    hasReport4b = true,
                    usagePages = summary.usagePages,
                    sanitizedSerial = sanitizedSerial,
                    productName = readSafeProductName(device),
                )
                activeSession = ActiveSession(
                    device = device,
                    connection = connection,
                    hidInterface = hidInterface,
                    inEndpoint = inEp,
                    outEndpoint = outEp,
                    identity = identity,
                )
                return@withLock Mm3aUsbResult.Ok(identity)
            }

            connection.releaseInterface(hidInterface)
        }

        connection.close()
        Mm3aUsbResult.Err(
            Mm3aUsbError.MissingReport4b(
                "No HID interface on ${device.deviceName} declared valid Report ID 0x4B",
            ),
        )
    }

    fun currentIdentity(): Mm3aUsbIdentity? = ioLock.withLock { activeSession?.identity }

    /**
     * 发送 64 字节 `HID 0x4B` 中断 OUT 报告，硬拒绝 `0x3A`（E-15）与未确认的 `0x05` 旁路（E-11）。
     */
    fun writeReport(
        frame: ByteArray,
        timeoutMs: Int = Mm3aUsbConstants.DEFAULT_IO_TIMEOUT_MS,
        allowConfirmedPowerOff: Boolean = false,
    ): Mm3aUsbResult<Unit> = ioLock.withLock {
        val session = activeSession
            ?: return@withLock Mm3aUsbResult.Err(Mm3aUsbError.NotConnected("No active MM3A USB session"))

        val validationError = validateOutgoingFrame(frame, allowConfirmedPowerOff)
        if (validationError != null) {
            return@withLock Mm3aUsbResult.Err(validationError)
        }

        val copy = frame.copyOf(Mm3aUsbConstants.HID_REPORT_LEN)
        val transferred = session.connection.bulkTransfer(
            session.outEndpoint,
            copy,
            Mm3aUsbConstants.HID_REPORT_LEN,
            ensurePositiveTimeout(timeoutMs),
        )
        when {
            transferred == Mm3aUsbConstants.HID_REPORT_LEN -> Mm3aUsbResult.Ok(Unit)
            transferred < 0 -> Mm3aUsbResult.Err(
                Mm3aUsbError.IoError("Interrupt OUT transfer failed (ret=$transferred)"),
            )

            else -> Mm3aUsbResult.Err(
                Mm3aUsbError.IoError(
                    "Short Interrupt OUT transfer: sent $transferred of ${Mm3aUsbConstants.HID_REPORT_LEN} bytes",
                ),
            )
        }
    }

    /**
     * 读取单帧 64 字节 `HID 0x4B` 中断 IN 报告。
     */
    fun readReport(
        timeoutMs: Int = Mm3aUsbConstants.DEFAULT_IO_TIMEOUT_MS,
    ): Mm3aUsbResult<ByteArray> = ioLock.withLock {
        val session = activeSession
            ?: return@withLock Mm3aUsbResult.Err(Mm3aUsbError.NotConnected("No active MM3A USB session"))

        readReportLocked(session, ensurePositiveTimeout(timeoutMs))
    }

    /**
     * 每次 GET 前最多执行 64 次短超时排空读取，清除陈旧中断队列项（ADR-007）。
     */
    fun drainStaleReports(
        maxReads: Int = Mm3aUsbConstants.HID_STALE_DRAIN_LIMIT,
    ): Mm3aUsbResult<Int> = ioLock.withLock {
        val session = activeSession
            ?: return@withLock Mm3aUsbResult.Err(Mm3aUsbError.NotConnected("No active MM3A USB session"))

        drainStaleLocked(session, maxReads)
    }

    /**
     * 串行执行标准 `HID 0x4B` GET 事务：先排空最多 64 帧陈旧数据，再发送读取帧并严格核对响应头。
     */
    fun transactGet(
        cmd: Int,
        payload: ByteArray = ByteArray(0),
        timeoutMs: Int = Mm3aUsbConstants.DEFAULT_IO_TIMEOUT_MS,
    ): Mm3aUsbResult<ByteArray> = ioLock.withLock {
        val session = activeSession
            ?: return@withLock Mm3aUsbResult.Err(Mm3aUsbError.NotConnected("No active MM3A USB session"))

        val requestFrame = buildFrame(Mm3aUsbConstants.HID_OP_READ, cmd, payload)
        if (requestFrame is Mm3aUsbResult.Err) {
            return@withLock requestFrame
        }
        val frameBytes = (requestFrame as Mm3aUsbResult.Ok).value

        val drainResult = drainStaleLocked(session, Mm3aUsbConstants.HID_STALE_DRAIN_LIMIT)
        if (drainResult is Mm3aUsbResult.Err) {
            return@withLock drainResult
        }

        val sent = session.connection.bulkTransfer(
            session.outEndpoint,
            frameBytes,
            Mm3aUsbConstants.HID_REPORT_LEN,
            ensurePositiveTimeout(timeoutMs),
        )
        if (sent != Mm3aUsbConstants.HID_REPORT_LEN) {
            return@withLock Mm3aUsbResult.Err(
                Mm3aUsbError.IoError("GET Interrupt OUT failed (sent=$sent)"),
            )
        }

        val readResult = readReportLocked(session, ensurePositiveTimeout(timeoutMs))
        if (readResult is Mm3aUsbResult.Err) {
            return@withLock readResult
        }
        val response = (readResult as Mm3aUsbResult.Ok).value

        val actualReportId = response[0].toInt() and 0xFF
        val actualOp = response[1].toInt() and 0xFF
        val actualCmd = response[2].toInt() and 0xFF
        if (actualReportId != Mm3aUsbConstants.HID_REPORT_ID ||
            actualOp != Mm3aUsbConstants.HID_OP_READ
        ) {
            return@withLock Mm3aUsbResult.Err(
                Mm3aUsbError.InvalidFrame(
                    "Unexpected header: id=0x${actualReportId.toString(16).uppercase()}, op=0x${actualOp.toString(16).uppercase()}",
                ),
            )
        }
        if (actualCmd != (cmd and 0xFF)) {
            return@withLock Mm3aUsbResult.Err(
                Mm3aUsbError.CommandCollision(expectedCmd = cmd and 0xFF, actualCmd = actualCmd),
            )
        }

        Mm3aUsbResult.Ok(response)
    }

    /**
     * 编码标准 64 字节 `HID 0x4B` 帧，拦截 `0x3A` 与 `0x05` 原始旁路。
     */
    fun buildFrame(op: Int, cmd: Int, payload: ByteArray): Mm3aUsbResult<ByteArray> {
        val maskedCmd = cmd and 0xFF
        if (maskedCmd == Mm3aUsbConstants.HID_CMD_FORBIDDEN_USB_OTA) {
            return Mm3aUsbResult.Err(
                Mm3aUsbError.ForbiddenCommand(
                    maskedCmd,
                    "Wired USB HID OTA 0x3A is permanently blocked (Errata E-15)",
                ),
            )
        }
        if (maskedCmd == Mm3aUsbConstants.HID_CMD_BT_CLEAR_POWEROFF) {
            return Mm3aUsbResult.Err(
                Mm3aUsbError.ForbiddenCommand(
                    maskedCmd,
                    "Raw HID 0x05 bypass is blocked; use buildConfirmedBtClearPowerOff() (Errata E-11)",
                ),
            )
        }
        if (payload.size > Mm3aUsbConstants.HID_MAX_PAYLOAD_LEN) {
            return Mm3aUsbResult.Err(
                Mm3aUsbError.InvalidFrame(
                    "Payload exceeds ${Mm3aUsbConstants.HID_MAX_PAYLOAD_LEN} bytes: ${payload.size}",
                ),
            )
        }

        val frame = ByteArray(Mm3aUsbConstants.HID_REPORT_LEN)
        frame[0] = Mm3aUsbConstants.HID_REPORT_ID.toByte()
        frame[1] = (op and 0xFF).toByte()
        frame[2] = maskedCmd.toByte()
        frame[3] = payload.size.toByte()
        payload.copyInto(frame, destinationOffset = Mm3aUsbConstants.HID_HEADER_LEN)
        return Mm3aUsbResult.Ok(frame)
    }

    /**
     * 显式确认后构造原厂 `HID 0x05` 清蓝牙配对并立即关机帧（勘误 E-11）。
     */
    fun buildConfirmedBtClearPowerOff(confirmed: Boolean): Mm3aUsbResult<ByteArray> {
        if (!confirmed) {
            return Mm3aUsbResult.Err(
                Mm3aUsbError.ForbiddenCommand(
                    Mm3aUsbConstants.HID_CMD_BT_CLEAR_POWEROFF,
                    "Explicit user confirmation required for HID 0x05 (Errata E-11)",
                ),
            )
        }
        val frame = ByteArray(Mm3aUsbConstants.HID_REPORT_LEN)
        frame[0] = Mm3aUsbConstants.HID_REPORT_ID.toByte()
        frame[1] = Mm3aUsbConstants.HID_OP_WRITE.toByte()
        frame[2] = Mm3aUsbConstants.HID_CMD_BT_CLEAR_POWEROFF.toByte()
        frame[3] = 0x01
        frame[4] = Mm3aUsbConstants.HID_BT_CLEAR_POWEROFF_PAYLOAD.toByte()
        return Mm3aUsbResult.Ok(frame)
    }

    override fun close() {
        unregisterPermissionReceiver()
        ioLock.withLock {
            closeSessionLocked()
        }
    }

    private fun closeSessionLocked() {
        val session = activeSession ?: return
        activeSession = null
        try {
            session.connection.releaseInterface(session.hidInterface)
        } finally {
            session.connection.close()
        }
    }

    private fun unregisterPermissionReceiver() {
        val receiver = permissionReceiver ?: return
        permissionReceiver = null
        try {
            context.unregisterReceiver(receiver)
        } catch (_: IllegalArgumentException) {
            // 接收器已注销时忽略系统重复注销异常
        }
    }

    private fun drainStaleLocked(session: ActiveSession, maxReads: Int): Mm3aUsbResult<Int> {
        val limit = maxReads.coerceIn(0, Mm3aUsbConstants.HID_STALE_DRAIN_LIMIT)
        val scratch = ByteArray(Mm3aUsbConstants.HID_REPORT_LEN)
        var drained = 0
        for (i in 0 until limit) {
            val read = session.connection.bulkTransfer(
                session.inEndpoint,
                scratch,
                Mm3aUsbConstants.HID_REPORT_LEN,
                Mm3aUsbConstants.DRAIN_READ_TIMEOUT_MS,
            )
            if (read <= 0) {
                break
            }
            drained += 1
        }
        return Mm3aUsbResult.Ok(drained)
    }

    private fun readReportLocked(session: ActiveSession, timeoutMs: Int): Mm3aUsbResult<ByteArray> {
        val buf = ByteArray(Mm3aUsbConstants.HID_REPORT_LEN)
        val read = session.connection.bulkTransfer(
            session.inEndpoint,
            buf,
            Mm3aUsbConstants.HID_REPORT_LEN,
            timeoutMs,
        )
        return when {
            read == Mm3aUsbConstants.HID_REPORT_LEN -> Mm3aUsbResult.Ok(buf)
            read < 0 -> Mm3aUsbResult.Err(
                Mm3aUsbError.Timeout("Interrupt IN timed out or failed (ret=$read, timeoutMs=$timeoutMs)"),
            )

            else -> Mm3aUsbResult.Err(
                Mm3aUsbError.IoError(
                    "Short Interrupt IN transfer: received $read of ${Mm3aUsbConstants.HID_REPORT_LEN} bytes",
                ),
            )
        }
    }

    private fun validateOutgoingFrame(
        frame: ByteArray,
        allowConfirmedPowerOff: Boolean,
    ): Mm3aUsbError? {
        if (frame.size != Mm3aUsbConstants.HID_REPORT_LEN) {
            return Mm3aUsbError.InvalidFrame(
                "Expected ${Mm3aUsbConstants.HID_REPORT_LEN}-byte report, got ${frame.size}",
            )
        }
        val reportId = frame[0].toInt() and 0xFF
        if (reportId != Mm3aUsbConstants.HID_REPORT_ID) {
            return Mm3aUsbError.InvalidFrame(
                "Expected report ID 0x4B, got 0x${reportId.toString(16).uppercase()}",
            )
        }
        val cmd = frame[2].toInt() and 0xFF
        if (cmd == Mm3aUsbConstants.HID_CMD_FORBIDDEN_USB_OTA) {
            return Mm3aUsbError.ForbiddenCommand(
                cmd,
                "Wired USB HID OTA 0x3A is permanently blocked (Errata E-15)",
            )
        }
        if (cmd == Mm3aUsbConstants.HID_CMD_BT_CLEAR_POWEROFF && !allowConfirmedPowerOff) {
            return Mm3aUsbError.ForbiddenCommand(
                cmd,
                "Raw HID 0x05 bypass blocked without explicit confirmation (Errata E-11)",
            )
        }
        val payloadLen = frame[3].toInt() and 0xFF
        if (payloadLen > Mm3aUsbConstants.HID_MAX_PAYLOAD_LEN) {
            return Mm3aUsbError.InvalidFrame("Invalid payload length field: $payloadLen")
        }
        return null
    }

    private fun findHidInterruptInterfaces(
        device: UsbDevice,
    ): List<Triple<UsbInterface, UsbEndpoint, UsbEndpoint>> {
        val matches = ArrayList<Triple<UsbInterface, UsbEndpoint, UsbEndpoint>>()
        for (i in 0 until device.interfaceCount) {
            val iface = device.getInterface(i)
            if (iface.interfaceClass != UsbConstants.USB_CLASS_HID) continue
            var inEp: UsbEndpoint? = null
            var outEp: UsbEndpoint? = null
            for (j in 0 until iface.endpointCount) {
                val ep = iface.getEndpoint(j)
                if (ep.type != UsbConstants.USB_ENDPOINT_XFER_INT) continue
                if (ep.direction == UsbConstants.USB_DIR_IN && inEp == null) {
                    inEp = ep
                } else if (ep.direction == UsbConstants.USB_DIR_OUT && outEp == null) {
                    outEp = ep
                }
            }
            if (inEp != null && outEp != null) {
                matches.add(Triple(iface, inEp, outEp))
            }
        }
        return matches
    }

    private fun ensurePositiveTimeout(timeoutMs: Int): Int =
        if (timeoutMs <= 0) Mm3aUsbConstants.DEFAULT_IO_TIMEOUT_MS else timeoutMs

    private fun extractUsbDevice(intent: Intent): UsbDevice? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent.getParcelableExtra(UsbManager.EXTRA_DEVICE, UsbDevice::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent.getParcelableExtra(UsbManager.EXTRA_DEVICE)
        }

    private fun readSafeSerial(connection: UsbDeviceConnection, device: UsbDevice): String? =
        try {
            connection.serial ?: device.serialNumber
        } catch (_: SecurityException) {
            null
        }

    private fun readSafeProductName(device: UsbDevice): String? =
        try {
            device.productName
        } catch (_: SecurityException) {
            null
        }
}
