//! Tauri 2 iOS 原生 `UITabBarController` 液态玻璃底栏插件。
//!
//! 本 crate 独立于根 workspace，将 Tauri 官方 `ios_plugin_binding!` 宏生成的 FFI 绑定
//! 隔离在本地 vendor 边界内，使主应用与核心 crate 完整保持 `unsafe_code = "deny"`。

pub mod models;

#[cfg(target_os = "ios")]
use tauri::{
    Manager, Runtime,
    ipc::{Channel as IpcChannel, InvokeResponseBody},
    plugin::{Builder, PluginHandle, TauriPlugin},
};

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_mm3a_ios_tabbar);

#[cfg(target_os = "ios")]
pub struct IosTabBarHandle<R: Runtime>(PluginHandle<R>);

#[cfg(target_os = "ios")]
impl<R: Runtime> IosTabBarHandle<R> {
    // Swift 插件方法会在内部切回 DispatchQueue.main 执行 UIKit 操作；
    // 必须使用异步 `run_mobile_plugin_async` 避免从主线程 IPC 阻塞通道导致主线程死锁。
    pub async fn get_capabilities(&self) -> Result<models::NativeIosTabBarCapabilities, String> {
        self.0
            .run_mobile_plugin_async("getCapabilities", serde_json::json!({}))
            .await
            .map_err(|err| err.to_string())
    }

    pub async fn configure(
        &self,
        args: &models::NativeIosTabBarConfigureArgs,
    ) -> Result<models::NativeIosTabBarCapabilities, String> {
        self.0
            .run_mobile_plugin_async("configure", args)
            .await
            .map_err(|err| err.to_string())
    }

    pub async fn set_active_tab(&self, tab_id: &str) -> Result<(), String> {
        self.0
            .run_mobile_plugin_async("setActiveTab", serde_json::json!({ "tabId": tab_id }))
            .await
            .map_err(|err| err.to_string())
    }

    pub async fn update_tabs(&self, items: &[models::NativeIosTabItem]) -> Result<(), String> {
        self.0
            .run_mobile_plugin_async("updateTabs", serde_json::json!({ "items": items }))
            .await
            .map_err(|err| err.to_string())
    }

    pub async fn set_appearance(
        &self,
        args: &models::NativeIosTabBarAppearanceArgs,
    ) -> Result<(), String> {
        self.0
            .run_mobile_plugin_async("setAppearance", args)
            .await
            .map_err(|err| err.to_string())
    }

    pub async fn set_locked(&self, locked: bool) -> Result<(), String> {
        self.0
            .run_mobile_plugin_async("setLocked", serde_json::json!({ "locked": locked }))
            .await
            .map_err(|err| err.to_string())
    }

    pub async fn set_hidden(&self, hidden: bool, animated: bool) -> Result<(), String> {
        self.0
            .run_mobile_plugin_async(
                "setHidden",
                serde_json::json!({ "hidden": hidden, "animated": animated }),
            )
            .await
            .map_err(|err| err.to_string())
    }

    pub fn on_tab_selected<F>(&self, handler: F) -> Result<(), String>
    where
        F: Fn(models::NativeTabSelectedEvent) + Send + Sync + 'static,
    {
        self.register_listener("tabSelected", move |json| {
            match serde_json::from_str::<models::NativeTabSelectedEvent>(&json) {
                Ok(evt) => handler(evt),
                Err(err) => {
                    eprintln!(
                        "[mm3a-ios-tabbar] failed to decode tabSelected event: {err}; payload={json}"
                    );
                }
            }
        })
    }

    pub fn on_locked_attempt<F>(&self, handler: F) -> Result<(), String>
    where
        F: Fn(models::NativeTabLockedAttemptEvent) + Send + Sync + 'static,
    {
        self.register_listener("lockedAttempt", move |json| {
            match serde_json::from_str::<models::NativeTabLockedAttemptEvent>(&json) {
                Ok(evt) => handler(evt),
                Err(err) => {
                    eprintln!(
                        "[mm3a-ios-tabbar] failed to decode lockedAttempt event: {err}; payload={json}"
                    );
                }
            }
        })
    }

    fn register_listener<F>(&self, event: &'static str, callback: F) -> Result<(), String>
    where
        F: Fn(String) + Send + Sync + 'static,
    {
        #[derive(serde::Serialize)]
        struct RegisterArgs {
            event: &'static str,
            handler: IpcChannel,
        }

        let channel = IpcChannel::new(move |body| {
            match body {
                InvokeResponseBody::Json(payload) => callback(payload),
                InvokeResponseBody::Raw(bytes) => {
                    eprintln!(
                        "[mm3a-ios-tabbar] unexpected raw payload ({} bytes) for event {event}",
                        bytes.len()
                    );
                }
            }
            Ok(())
        });

        self.0
            .run_mobile_plugin::<()>(
                "registerListener",
                RegisterArgs {
                    event,
                    handler: channel,
                },
            )
            .map_err(|err| err.to_string())
    }
}

#[cfg(target_os = "ios")]
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("mm3a-ios-tabbar")
        .setup(|app, api| {
            let handle = api.register_ios_plugin(init_plugin_mm3a_ios_tabbar)?;
            app.manage(IosTabBarHandle(handle));
            Ok(())
        })
        .build()
}
