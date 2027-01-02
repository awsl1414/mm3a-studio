package com.mm3a.studio

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.view.View
import android.webkit.JavascriptInterface
import android.webkit.PermissionRequest
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.Keep
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import java.util.Locale

class MainActivity : TauriActivity() {
  // 禁用 WryActivity 在 setWebView() 中默认追加的返回回调，
  // 防止其按 LIFO 顺序压在自定义分层返回栈之上直接销毁 Activity。
  override val handleBackNavigation: Boolean = false

  private var pendingAudioPermissionRequest: PermissionRequest? = null
  private var pendingFilePathCallback: ValueCallback<Array<Uri>>? = null
  private var studioWebView: WebView? = null
  private var insetsHostView: View? = null
  private var latestSafeTopDp: Float = 0f
  private var latestSafeBottomDp: Float = 0f
  private var latestSafeLeftDp: Float = 0f
  private var latestSafeRightDp: Float = 0f
  private var lastRequestedLightSystemBars: Boolean? = null
  private var isHandlingBack: Boolean = false
  private val resetBackHandlingRunnable = Runnable { isHandlingBack = false }

  private val requestAudioPermissionLauncher =
    registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
      val req = pendingAudioPermissionRequest
      pendingAudioPermissionRequest = null
      if (req != null) {
        if (isFinishing || isDestroyed) {
          runCatching { req.deny() }
          return@registerForActivityResult
        }
        runCatching {
          if (granted) {
            req.grant(arrayOf(PermissionRequest.RESOURCE_AUDIO_CAPTURE))
          } else {
            req.deny()
          }
        }
      }
    }

  // Android 7.0/7.1 (API 24-25) 缺少 WebView.getWebChromeClient()，
  // 需兜底承接 <input type="file"> 以保证 .fot 固件导入可用。
  private val fallbackFileChooserLauncher =
    registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
      val callback = pendingFilePathCallback
      pendingFilePathCallback = null
      if (callback == null) return@registerForActivityResult

      val uris: Array<Uri>? =
        if (result.resultCode == RESULT_OK) {
          val data = result.data
          val clipData = data?.clipData
          if (clipData != null && clipData.itemCount > 0) {
            Array(clipData.itemCount) { idx -> clipData.getItemAt(idx).uri }
          } else {
            WebChromeClient.FileChooserParams.parseResult(result.resultCode, data)
          }
        } else {
          null
        }
      runCatching { callback.onReceiveValue(uris) }
    }

  @Keep
  private inner class StudioAndroidBridge {
    @Keep
    @JavascriptInterface
    fun setSystemBarScheme(scheme: String?) {
      val isLight = scheme == "light"
      runOnUiThread {
        if (isFinishing || isDestroyed) return@runOnUiThread
        lastRequestedLightSystemBars = isLight
        applySystemBarAppearance(isLight)
      }
    }

    @Keep
    @JavascriptInterface
    fun requestSafeAreaInsets() {
      runOnUiThread {
        if (isFinishing || isDestroyed) return@runOnUiThread
        (insetsHostView ?: window.decorView).let { ViewCompat.requestApplyInsets(it) }
        injectSafeAreaInsets()
      }
    }
  }

  private fun isTrustedAppOrigin(origin: Uri?): Boolean {
    if (origin == null) return false
    val scheme = origin.scheme?.lowercase(Locale.US) ?: return false
    val host = origin.host?.lowercase(Locale.US) ?: return false
    if (scheme != "https" && scheme != "http") return false
    if (host == "tauri.localhost") return true
    return BuildConfig.DEBUG && (host == "localhost" || host == "127.0.0.1")
  }

  private fun applySystemBarAppearance(isLight: Boolean) {
    val controller = WindowInsetsControllerCompat(window, window.decorView)
    controller.isAppearanceLightStatusBars = isLight
    controller.isAppearanceLightNavigationBars = isLight
  }

  private fun injectSafeAreaInsets(webView: WebView? = studioWebView) {
    val target = webView ?: return
    val topCss = String.format(Locale.US, "%.2fpx", latestSafeTopDp)
    val bottomCss = String.format(Locale.US, "%.2fpx", latestSafeBottomDp)
    val leftCss = String.format(Locale.US, "%.2fpx", latestSafeLeftDp)
    val rightCss = String.format(Locale.US, "%.2fpx", latestSafeRightDp)
    val script =
      "(function(){var s=document.documentElement&&document.documentElement.style;" +
        "if(!s)return;" +
        "s.setProperty('--android-safe-top','$topCss');" +
        "s.setProperty('--android-safe-bottom','$bottomCss');" +
        "s.setProperty('--android-safe-left','$leftCss');" +
        "s.setProperty('--android-safe-right','$rightCss');})();"
    runOnUiThread {
      if (isFinishing || isDestroyed) return@runOnUiThread
      target.evaluateJavascript(script, null)
    }
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    // Keep status and gesture navigation bars fully transparent so the WebView
    // receives accurate env(safe-area-inset-*) and --android-safe-* values.
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT),
      navigationBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT),
    )
    super.onCreate(savedInstanceState)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
      window.isNavigationBarContrastEnforced = false
    }

    // 挂载于 android.R.id.content 并透传系统默认 WindowInsets 分发，
    // 同时采集竖屏上下与横屏左右安全区（转 CSS dp），避免覆写 DecorView 默认行为。
    val host = findViewById<View>(android.R.id.content) ?: window.decorView
    insetsHostView = host
    ViewCompat.setOnApplyWindowInsetsListener(host) { view, windowInsets ->
      val statusAndCutout =
        windowInsets.getInsets(
          WindowInsetsCompat.Type.statusBars() or WindowInsetsCompat.Type.displayCutout(),
        )
      val navBars = windowInsets.getInsets(WindowInsetsCompat.Type.navigationBars())
      val density = resources.displayMetrics.density.coerceAtLeast(1f)
      latestSafeTopDp = statusAndCutout.top / density
      latestSafeBottomDp = navBars.bottom / density
      latestSafeLeftDp = maxOf(statusAndCutout.left, navBars.left) / density
      latestSafeRightDp = maxOf(statusAndCutout.right, navBars.right) / density
      injectSafeAreaInsets()
      ViewCompat.onApplyWindowInsets(view, windowInsets)
    }
    ViewCompat.requestApplyInsets(host)

    onBackPressedDispatcher.addCallback(
      this,
      object : OnBackPressedCallback(true) {
        override fun handleOnBackPressed() {
          if (isFinishing || isDestroyed || isHandlingBack) {
            return
          }
          val wv = studioWebView
          if (wv == null) {
            moveTaskToBack(true)
            return
          }
          isHandlingBack = true
          window.decorView.removeCallbacks(resetBackHandlingRunnable)
          window.decorView.postDelayed(resetBackHandlingRunnable, 1500L)
          wv.evaluateJavascript(
            "(function(){try{return typeof window.__mm3aHandleAndroidBack==='function'?window.__mm3aHandleAndroidBack():'root';}catch(_e){return 'root';}})()",
          ) { rawResult ->
            window.decorView.removeCallbacks(resetBackHandlingRunnable)
            isHandlingBack = false
            if (isFinishing || isDestroyed) {
              return@evaluateJavascript
            }
            val normalized = rawResult?.trim()?.trim('"')
            val consumed = normalized == "consumed" || normalized == "true"
            if (!consumed) {
              moveTaskToBack(true)
            }
          }
        }
      },
    )
  }

  override fun onResume() {
    super.onResume()
    lastRequestedLightSystemBars?.let { applySystemBarAppearance(it) }
    (insetsHostView ?: window.decorView).let { ViewCompat.requestApplyInsets(it) }
    injectSafeAreaInsets()
  }

  override fun onWindowFocusChanged(hasFocus: Boolean) {
    super.onWindowFocusChanged(hasFocus)
    if (hasFocus) {
      lastRequestedLightSystemBars?.let { applySystemBarAppearance(it) }
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    studioWebView = webView
    webView.addJavascriptInterface(StudioAndroidBridge(), "__mm3aAndroidBridge")
    (insetsHostView ?: window.decorView).let { ViewCompat.requestApplyInsets(it) }
    injectSafeAreaInsets(webView)
    val delegateClient =
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        webView.webChromeClient
      } else {
        null
      }
    webView.webChromeClient = object : WebChromeClient() {
      override fun onPermissionRequest(request: PermissionRequest) {
        val wantsAudio = request.resources.contains(PermissionRequest.RESOURCE_AUDIO_CAPTURE)
        if (!wantsAudio || !isTrustedAppOrigin(request.origin)) {
          runCatching { request.deny() }
          return
        }
        val alreadyGranted =
          ContextCompat.checkSelfPermission(
            this@MainActivity,
            Manifest.permission.RECORD_AUDIO,
          ) == PackageManager.PERMISSION_GRANTED
        if (alreadyGranted) {
          runCatching { request.grant(arrayOf(PermissionRequest.RESOURCE_AUDIO_CAPTURE)) }
          return
        }
        pendingAudioPermissionRequest?.let { prev -> runCatching { prev.deny() } }
        pendingAudioPermissionRequest = request
        requestAudioPermissionLauncher.launch(Manifest.permission.RECORD_AUDIO)
      }

      override fun onPermissionRequestCanceled(request: PermissionRequest) {
        if (pendingAudioPermissionRequest === request) {
          pendingAudioPermissionRequest = null
        }
        delegateClient?.onPermissionRequestCanceled(request)
      }

      // Forward file chooser and core UI callbacks so <input type="file"> (.fot import)
      // continues working through Tauri's default WebChromeClient (and API 24-25 fallback).
      override fun onShowFileChooser(
        view: WebView?,
        filePathCallback: ValueCallback<Array<Uri>>?,
        fileChooserParams: FileChooserParams?,
      ): Boolean {
        if (delegateClient != null) {
          return delegateClient.onShowFileChooser(view, filePathCallback, fileChooserParams)
        }
        if (filePathCallback == null) {
          return false
        }
        pendingFilePathCallback?.let { prev -> runCatching { prev.onReceiveValue(null) } }
        pendingFilePathCallback = filePathCallback
        val intent =
          runCatching { fileChooserParams?.createIntent() }.getOrNull()
            ?: Intent(Intent.ACTION_GET_CONTENT).apply {
              addCategory(Intent.CATEGORY_OPENABLE)
              type = "*/*"
            }
        return runCatching {
          fallbackFileChooserLauncher.launch(intent)
          true
        }.getOrElse {
          pendingFilePathCallback = null
          runCatching { filePathCallback.onReceiveValue(null) }
          false
        }
      }

      override fun onConsoleMessage(consoleMessage: android.webkit.ConsoleMessage?): Boolean {
        return delegateClient?.onConsoleMessage(consoleMessage)
          ?: super.onConsoleMessage(consoleMessage)
      }

      override fun onJsAlert(
        view: WebView?,
        url: String?,
        message: String?,
        result: android.webkit.JsResult?,
      ): Boolean {
        return delegateClient?.onJsAlert(view, url, message, result)
          ?: super.onJsAlert(view, url, message, result)
      }

      override fun onJsConfirm(
        view: WebView?,
        url: String?,
        message: String?,
        result: android.webkit.JsResult?,
      ): Boolean {
        return delegateClient?.onJsConfirm(view, url, message, result)
          ?: super.onJsConfirm(view, url, message, result)
      }

      override fun onJsPrompt(
        view: WebView?,
        url: String?,
        message: String?,
        defaultValue: String?,
        result: android.webkit.JsPromptResult?,
      ): Boolean {
        return delegateClient?.onJsPrompt(view, url, message, defaultValue, result)
          ?: super.onJsPrompt(view, url, message, defaultValue, result)
      }

      override fun onProgressChanged(view: WebView?, newProgress: Int) {
        delegateClient?.onProgressChanged(view, newProgress)
          ?: super.onProgressChanged(view, newProgress)
        if (newProgress >= 100) {
          injectSafeAreaInsets(view)
        }
      }

      override fun onReceivedTitle(view: WebView?, title: String?) {
        delegateClient?.onReceivedTitle(view, title)
          ?: super.onReceivedTitle(view, title)
      }
    }
  }

  override fun onDestroy() {
    window.decorView.removeCallbacks(resetBackHandlingRunnable)
    isHandlingBack = false
    insetsHostView?.let { ViewCompat.setOnApplyWindowInsetsListener(it, null) }
    insetsHostView = null
    runCatching { studioWebView?.removeJavascriptInterface("__mm3aAndroidBridge") }
    studioWebView = null
    pendingFilePathCallback?.let { cb -> runCatching { cb.onReceiveValue(null) } }
    pendingFilePathCallback = null
    pendingAudioPermissionRequest?.let { req -> runCatching { req.deny() } }
    pendingAudioPermissionRequest = null
    super.onDestroy()
  }
}
