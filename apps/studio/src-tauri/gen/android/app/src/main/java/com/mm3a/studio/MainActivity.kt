package com.mm3a.studio

import android.Manifest
import android.content.pm.PackageManager
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.webkit.PermissionRequest
import android.webkit.WebChromeClient
import android.webkit.WebView
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat

class MainActivity : TauriActivity() {
  private var pendingAudioPermissionRequest: PermissionRequest? = null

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

  override fun onCreate(savedInstanceState: Bundle?) {
    // Keep status and gesture navigation bars fully transparent so the WebView
    // receives accurate env(safe-area-inset-*) values for MobileShell & 4-Tab Dock.
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT),
      navigationBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT),
    )
    super.onCreate(savedInstanceState)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
      window.isNavigationBarContrastEnforced = false
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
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
      }

      override fun onReceivedTitle(view: WebView?, title: String?) {
        delegateClient?.onReceivedTitle(view, title)
          ?: super.onReceivedTitle(view, title)
      }
    }
  }

  override fun onDestroy() {
    pendingAudioPermissionRequest?.deny()
    pendingAudioPermissionRequest = null
    super.onDestroy()
  }
}
