//! Saves Wi-Fi credentials in flash (NVS) so they survive reboots.
//!
//! Keys in namespace "wifi_cfg":
//!   ssid  — empty string means "forgotten" (device will open the setup portal)
//!   pass

use anyhow::Result;
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub struct WifiCredentials {
    pub ssid: String,
    pub password: String,
}

/// Cheap to clone — all clones share the same NVS handle.
#[derive(Clone)]
pub struct WifiStore(Arc<Mutex<EspNvs<NvsDefault>>>);

impl WifiStore {
    pub fn new(partition: EspDefaultNvsPartition) -> Result<Self> {
        let nvs = EspNvs::new(partition, "wifi_cfg", true)?;
        Ok(Self(Arc::new(Mutex::new(nvs))))
    }

    /// Write the compiled-in defaults only on the very first boot (nothing stored yet).
    /// After "Forget", the empty ssid stays stored, so defaults are not restored.
    pub fn seed_defaults(&self, ssid: &str, password: &str) -> Result<()> {
        let nvs = self.0.lock().unwrap();
        let never_written = nvs.str_len("ssid")?.is_none();
        if never_written && !ssid.is_empty() {
            nvs.set_str("ssid", ssid)?;
            nvs.set_str("pass", password)?;
        }
        Ok(())
    }

    pub fn load(&self) -> Result<Option<WifiCredentials>> {
        let nvs = self.0.lock().unwrap();
        let mut ssid_buf = [0u8; 33]; // 32 chars + NUL
        let mut pass_buf = [0u8; 65]; // 64 chars + NUL
        let ssid = nvs.get_str("ssid", &mut ssid_buf)?.unwrap_or("").to_owned();
        let password = nvs.get_str("pass", &mut pass_buf)?.unwrap_or("").to_owned();
        Ok((!ssid.is_empty()).then_some(WifiCredentials { ssid, password }))
    }

    pub fn save(&self, creds: &WifiCredentials) -> Result<()> {
        let nvs = self.0.lock().unwrap();
        nvs.set_str("ssid", &creds.ssid)?;
        nvs.set_str("pass", &creds.password)?;
        Ok(())
    }

    pub fn forget(&self) -> Result<()> {
        let nvs = self.0.lock().unwrap();
        nvs.set_str("ssid", "")?;
        nvs.set_str("pass", "")?;
        Ok(())
    }
}
