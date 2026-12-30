package com.mm3a.studio.permissions

import android.Manifest
import android.app.Activity
import android.bluetooth.BluetoothManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat

/**
 * Android 12+（API 31+）BLE 蓝牙权限状态机。
 *
 * 与 `AndroidManifest.mm3a-overlay.xml` 保持一致：
 * API 31+ 仅申请 `BLUETOOTH_SCAN`（`neverForLocation`）与 `BLUETOOTH_CONNECT`，
 * 严禁索取多余的精确定位权限；权限被拒时显式返回可恢复状态而非崩溃或伪造设备。
 */
sealed class BluetoothPermissionState {
    /** 全部所需蓝牙运行时权限已授予。 */
    data object Granted : BluetoothPermissionState()

    /** 缺少权限，且系统建议先向用户展示用途说明。 */
    data class ShouldShowRationale(val missingPermissions: List<String>) :
        BluetoothPermissionState()

    /** 权限已拒绝（可再次发起弹窗请求）。 */
    data class Denied(val missingPermissions: List<String>) : BluetoothPermissionState()

    /** 用户勾选“不再询问”或系统永久拒绝，需引导前往系统应用设置页。 */
    data class PermanentlyDenied(val missingPermissions: List<String>) :
        BluetoothPermissionState()
}

/**
 * Bluetooth Adapter 开关与硬件可用性检查结果。
 */
sealed class BluetoothAdapterState {
    data object Ready : BluetoothAdapterState()
    data object Disabled : BluetoothAdapterState()
    data object Unsupported : BluetoothAdapterState()
    data class MissingPermission(val missingPermissions: List<String>) : BluetoothAdapterState()
}

class Mm3aBluetoothPermissionHelper(
    private val activity: ComponentActivity,
    private val onStateChanged: (BluetoothPermissionState) -> Unit,
) {
    private val prefs = activity.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    private val launcher: ActivityResultLauncher<Array<String>> =
        activity.registerForActivityResult(
            ActivityResultContracts.RequestMultiplePermissions(),
        ) { _ ->
            prefs.edit().putBoolean(KEY_REQUESTED_ONCE, true).apply()
            onStateChanged(evaluateState(activity, hasRequestedBefore = true))
        }

    /**
     * 立即检查当前蓝牙运行时权限状态。
     */
    fun checkCurrentState(): BluetoothPermissionState {
        val requestedBefore = prefs.getBoolean(KEY_REQUESTED_ONCE, false)
        return evaluateState(activity, requestedBefore)
    }

    /**
     * 发起蓝牙运行时权限请求；若已全部授权则直接回调 [BluetoothPermissionState.Granted]。
     */
    fun requestIfNeeded() {
        val missing = missingPermissions(activity)
        if (missing.isEmpty()) {
            onStateChanged(BluetoothPermissionState.Granted)
            return
        }
        launcher.launch(missing.toTypedArray())
    }

    companion object {
        private const val PREFS_NAME = "mm3a_ble_permission_prefs"
        private const val KEY_REQUESTED_ONCE = "ble_permission_requested_once"

        /**
         * 返回当前系统版本所需的蓝牙运行时权限集合。
         * API 31+ 仅包含 `BLUETOOTH_SCAN` 与 `BLUETOOTH_CONNECT`（Manifest 已声明 `neverForLocation`）。
         */
        fun requiredPermissions(): List<String> =
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                listOf(
                    Manifest.permission.BLUETOOTH_SCAN,
                    Manifest.permission.BLUETOOTH_CONNECT,
                )
            } else {
                // API <= 30 的 BLUETOOTH / BLUETOOTH_ADMIN 为安装时普通权限，不主动索取定位权限
                emptyList()
            }

        fun missingPermissions(context: Context): List<String> =
            requiredPermissions().filter { permission ->
                ContextCompat.checkSelfPermission(context, permission) !=
                    PackageManager.PERMISSION_GRANTED
            }

        fun evaluateState(
            activity: Activity,
            hasRequestedBefore: Boolean,
        ): BluetoothPermissionState {
            val missing = missingPermissions(activity)
            if (missing.isEmpty()) {
                return BluetoothPermissionState.Granted
            }
            val shouldShowRationale = missing.any { permission ->
                ActivityCompat.shouldShowRequestPermissionRationale(activity, permission)
            }
            return when {
                shouldShowRationale -> BluetoothPermissionState.ShouldShowRationale(missing)
                hasRequestedBefore -> BluetoothPermissionState.PermanentlyDenied(missing)
                else -> BluetoothPermissionState.Denied(missing)
            }
        }

        /**
         * 检查设备 BLE 适配器状态，缺失 `BLUETOOTH_CONNECT` 时返回显式错误态而不抛 `SecurityException`。
         */
        fun checkAdapterState(context: Context): BluetoothAdapterState {
            val missing = missingPermissions(context)
            if (missing.isNotEmpty()) {
                return BluetoothAdapterState.MissingPermission(missing)
            }
            val manager = context.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager
                ?: return BluetoothAdapterState.Unsupported
            val adapter = manager.adapter ?: return BluetoothAdapterState.Unsupported
            if (!context.packageManager.hasSystemFeature(PackageManager.FEATURE_BLUETOOTH_LE)) {
                return BluetoothAdapterState.Unsupported
            }
            return if (adapter.isEnabled) {
                BluetoothAdapterState.Ready
            } else {
                BluetoothAdapterState.Disabled
            }
        }

        /**
         * 构造系统应用设置页面 Intent，供用户在“不再询问”后手动开启“附近设备”权限。
         */
        fun createAppSettingsIntent(context: Context): Intent =
            Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
                data = Uri.fromParts("package", context.packageName, null)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
    }
}
