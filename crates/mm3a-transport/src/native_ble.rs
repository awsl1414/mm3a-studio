//! Native BLE adapter initialization helper backed by `btleplug` (enabled via `native-ble` feature).

use btleplug::api::Manager as _;
use btleplug::platform::{Adapter, Manager};

use crate::traits::TransportError;

/// Discovers available BLE adapters via `btleplug`.
pub async fn list_ble_adapters() -> Result<Vec<Adapter>, TransportError> {
    let manager = Manager::new().await.map_err(|err| TransportError::Io {
        message: format!("btleplug manager initialization failed: {err}"),
    })?;
    manager.adapters().await.map_err(|err| TransportError::Io {
        message: format!("failed to enumerate BLE adapters: {err}"),
    })
}
