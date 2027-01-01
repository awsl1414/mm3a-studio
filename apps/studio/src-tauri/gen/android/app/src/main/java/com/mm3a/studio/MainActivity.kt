package com.mm3a.studio

import android.Manifest
import android.content.pm.PackageManager
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.webkit.JavascriptInterface
import android.webkit.PermissionRequest
import android.webkit.WebChromeClient
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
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
  private var studioWebView: WebView? = null
  private var latestSafeTopDp: Float = 0f
  private var latestSafeBottomDp: Float = 0f
  private var lastRequestedLightSystemBars: Boolean? = null

  private val requestAudioPermissionLauncher =
    registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
      val req = pendingAudioPermissionRequest
      pendingAudioPermissionRequest = null
      if (req != null) {
        if (granted) {
          req.grant(arrayOf(PermissionRequest.RESOURCE_AUDIO_CAPTURE))
        } else {
          req.deny()
        }
      }
    }

  private inner class StudioAndroidBridge {
    @JavascriptInterface
    fun setSystemBarScheme(scheme: String?) {
      val isLight = scheme == "light"
      runOnUiThread {
        lastRequestedLightSystemBars = isLight
        applySystemBarAppearance(isLight)
      }
    }

    @JavascriptInterface
    fun requestSafeAreaInsets() {
      runOnUiThread {
        ViewCompat.requestApplyInsets(window.decorView)
        injectSafeAreaInsets()
      }
    }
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
    val script =
      "(function(){var s=document.documentElement&&document.documentElement.style;" +
        "if(!s)return;" +
        "s.setProperty('--android-safe-top','$topCss');" +
        "s.setProperty('--android-safe-bottom','$bottomCss');})();"
    runOnUiThread {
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

    // 读取真实状态栏/挖孔屏与手势导航条安全区（转 CSS dp），规避部分 Android WebView
    // 在 edge-to-edge 模式下 env(safe-area-inset-*) 恒为 0px 的问题。
    ViewCompat.setOnApplyWindowInsetsListener(window.decorView) { _, windowInsets ->
      val topMask =
        WindowInsetsCompat.Type.statusBars() or WindowInsetsCompat.Type.displayCutout()
      val topPx = windowInsets.getInsets(topMask).top
      val bottomPx = windowInsets.getInsets(WindowInsetsCompat.Type.navigationBars()).bottom
      val density = resources.displayMetrics.density.coerceAtLeast(1f)
      latestSafeTopDp = topPx / density
      latestSafeBottomDp = bottomPx / density
      injectSafeAreaInsets()
      windowInsets
    }
    ViewCompat.requestApplyInsets(window.decorView)

    onBackPressedDispatcher.addCallback(
      this,
      object : OnBackPressedCallback(true) {
        override fun handleOnBackPressed() {
          val wv = studioWebView
          if (wv == null) {
            moveTaskToBack(true)
            return
          }
          wv.evaluateJavascript(
            "(function(){try{return typeof window.__mm3aHandleAndroidBack==='function'?window.__mm3aHandleAndroidBack():'root';}catch(_e){return 'root';}})()",
          ) { rawResult ->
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
    ViewCompat.requestApplyInsets(window.decorView)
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
    ViewCompat.requestApplyInsets(window.decorView)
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
        val originHost = request.origin?.host?.lowercase()
        val isAppOrigin =
          originHost == null ||
            originHost == "localhost" ||
            originHost == "127.0.0.1" ||
            originHost == "tauri.localhost"
        if (!wantsAudio || !isAppOrigin) {
          request.deny()
          return
        }
        val alreadyGranted =
          ContextCompat.checkSelfPermission(
            this@MainActivity,
            Manifest.permission.RECORD_AUDIO,
          ) == PackageManager.PERMISSION_GRANTED
        if (alreadyGranted) {
          request.grant(arrayOf(PermissionRequest.RESOURCE_AUDIO_CAPTURE))
          return
        }
        pendingAudioPermissionRequest?.deny()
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
      // continues working through Tauri's default WebChromeClient.
      override fun onShowFileChooser(
        view: WebView?,
        filePathCallback: android.webkit.ValueCallback<Array<android.net.Uri>>?,
        fileChooserParams: FileChooserParams?,
      ): Boolean {
        return delegateClient?.onShowFileChooser(view, filePathCallback, fileChooserParams)
          ?: super.onShowFileChooser(view, filePathCallback, fileChooserParams)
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
    studioWebView = null
    pendingAudioPermissionRequest?.deny()
    pendingAudioPermissionRequest = null
    super.onDestroy()
  }
}
