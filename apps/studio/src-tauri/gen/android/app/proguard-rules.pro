# Keep annotations (including @JavascriptInterface) for WebView JS bridge reflection under R8.
-keepattributes *Annotation*

# Preserve MainActivity.StudioAndroidBridge and its @JavascriptInterface methods in release builds.
-keep class com.mm3a.studio.MainActivity$StudioAndroidBridge { *; }
-keepclassmembers class com.mm3a.studio.MainActivity$StudioAndroidBridge {
    @android.webkit.JavascriptInterface <methods>;
}
