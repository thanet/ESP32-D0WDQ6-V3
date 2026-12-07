//! Wi-Fi station: connect with retries, then keep the connection alive in the background.

use crate::wifi_store::WifiCredentials;
use anyhow::{anyhow, bail, Result};
use esp_idf_svc::{
    hal::delay::FreeRtos,
    wifi::{AuthMethod, BlockingWifi, ClientConfiguration, Configuration, EspWifi},
};
use log::{info, warn};
use std::{
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

/// Shared between main, the reconnect thread and the web settings page.
pub type SharedWifi = Arc<Mutex<BlockingWifi<EspWifi<'static>>>>;

pub fn client_config(creds: &WifiCredentials) -> Result<ClientConfiguration> {
    Ok(ClientConfiguration {
        ssid: creds.ssid.as_str().try_into().map_err(|_| anyhow!("SSID too long"))?,
        password: creds.password.as_str().try_into().map_err(|_| anyhow!("password too long"))?,
        auth_method: if creds.password.is_empty() {
            AuthMethod::None
        } else {
            AuthMethod::WPA2Personal // minimum accepted; WPA2/WPA3 routers both work
        },
        ..Default::default()
    })
}

/// Try to join `creds.ssid` up to `attempts` times.
pub fn connect_with_retry(wifi: &SharedWifi, creds: &WifiCredentials, attempts: u32) -> Result<()> {
    let mut w = wifi.lock().unwrap();
    w.set_configuration(&Configuration::Client(client_config(creds)?))?;
    if !w.is_started()? {
        w.start()?;
    }

    for attempt in 1..=attempts {
        info!("กำลังเชื่อมต่อ Wi-Fi '{}' (ครั้งที่ {attempt}/{attempts})", creds.ssid);
        match w.connect().and_then(|_| w.wait_netif_up()) {
            Ok(()) => {
                let ip = w.wifi().sta_netif().get_ip_info()?.ip;
                info!("เชื่อมต่อ Wi-Fi สำเร็จ, IP = {ip}");
                // Default "modem sleep" naps between packets -> jerky video. Keep the radio awake.
                unsafe {
                    esp_idf_svc::sys::esp_wifi_set_ps(esp_idf_svc::sys::wifi_ps_type_t_WIFI_PS_NONE);
                }
                return Ok(());
            }
            Err(e) => {
                warn!("เชื่อมต่อไม่สำเร็จ: {e}");
                let _ = w.disconnect();
                FreeRtos::delay_ms(2000);
            }
        }
    }
    bail!("เชื่อมต่อ '{}' ไม่สำเร็จหลังลอง {attempts} ครั้ง", creds.ssid)
}

/// Background thread: every 5 s check the link; if it dropped, reconnect.
/// Waits longer between failed attempts (5 s -> 10 s -> ... max 60 s).
pub fn spawn_reconnect_monitor(wifi: SharedWifi) -> Result<()> {
    thread::Builder::new()
        .name("wifi-monitor".into())
        .stack_size(6144)
        .spawn(move || {
            let mut wait_s = 5;
            loop {
                thread::sleep(Duration::from_secs(wait_s));
                let mut w = wifi.lock().unwrap();
                if w.is_connected().unwrap_or(false) {
                    wait_s = 5;
                    continue;
                }
                warn!("Wi-Fi หลุด — กำลังเชื่อมต่อใหม่...");
                let _ = w.disconnect();
                match w.connect().and_then(|_| w.wait_netif_up()) {
                    Ok(()) => {
                        let ip = w.wifi().sta_netif().get_ip_info().map(|i| i.ip.to_string());
                        info!("เชื่อมต่อใหม่สำเร็จ, IP = {}", ip.unwrap_or_default());
                        wait_s = 5;
                    }
                    Err(e) => {
                        warn!("เชื่อมต่อใหม่ไม่สำเร็จ: {e} (ลองใหม่ใน {} s)", wait_s * 2);
                        wait_s = (wait_s * 2).min(60);
                    }
                }
            }
        })?;
    Ok(())
}
