mod camera;
mod camera_control;
mod captive_portal;
mod http_server;
mod wifi;
mod wifi_store;

use anyhow::Result;
use esp_idf_svc::{
    eventloop::EspSystemEventLoop,
    hal::{
        delay::FreeRtos,
        gpio::{PinDriver, Pull},
        peripherals::Peripherals,
    },
    log::EspLogger,
    nvs::EspDefaultNvsPartition,
    sys as esp_idf_sys,
    wifi::{BlockingWifi, EspWifi},
};
use log::{error, info, warn};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use camera_control::CameraSettings;
use wifi::SharedWifi;
use wifi_store::WifiStore;

// First-boot defaults only: copied into flash once, afterwards change Wi-Fi from the
// web page (/wifi). You can set these to "" to start in setup mode on first boot.
const DEFAULT_WIFI_SSID: &str = ""; // empty = start in setup mode (enter Wi-Fi on the web page)
const DEFAULT_WIFI_PASS: &str = "";

const CONNECT_ATTEMPTS: u32 = 5;
/// In setup mode with a saved network, reboot after this long to retry it
/// (e.g. the router was just off for a while)
const PORTAL_TIMEOUT: Duration = Duration::from_secs(5 * 60);

fn main() -> Result<()> {
    esp_idf_sys::link_patches();
    EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let sys_loop = EspSystemEventLoop::take()?;
    let nvs = EspDefaultNvsPartition::take()?;

    // Hold the GIO0 (BOOT) button while pressing RESET -> open Wi-Fi setup
    let force_setup = {
        let boot = PinDriver::input(peripherals.pins.gpio0, Pull::Up)?;
        FreeRtos::delay_ms(10);
        boot.is_low()
    };
    if force_setup {
        info!("กดปุ่ม BOOT ค้างไว้ — เข้าโหมดตั้งค่า Wi-Fi");
    }

    // Wi-Fi starts BEFORE the camera: the radio's start-up current burst corrupts
    // camera data on this board (NO-SOI errors, even a watchdog crash).
    let store = WifiStore::new(nvs.clone())?;
    store.seed_defaults(DEFAULT_WIFI_SSID, DEFAULT_WIFI_PASS)?;
    let cam_settings = CameraSettings::new(nvs.clone())?;

    let wifi: SharedWifi = Arc::new(Mutex::new(BlockingWifi::wrap(
        EspWifi::new(peripherals.modem, sys_loop.clone(), Some(nvs))?,
        sys_loop,
    )?));

    let saved = store.load()?;
    let connected = match (&saved, force_setup) {
        (Some(creds), false) => match wifi::connect_with_retry(&wifi, creds, CONNECT_ATTEMPTS) {
            Ok(()) => true,
            Err(e) => {
                warn!("{e}");
                false
            }
        },
        _ => false,
    };

    if !connected {
        // Only auto-retry the saved network if there is one and setup wasn't requested
        let timeout = (saved.is_some() && !force_setup).then_some(PORTAL_TIMEOUT);
        captive_portal::run(wifi, store, timeout)?;
        return Ok(()); // not reached: run() reboots when done
    }

    wifi::spawn_reconnect_monitor(wifi.clone())?;

    // Camera only in normal mode (setup mode doesn't need it).
    // A camera failure still leaves the web page and Wi-Fi settings working.
    let camera_ok = match camera::init_camera() {
        Ok(()) => {
            camera_control::init_autofocus();
            cam_settings.restore(); // settings saved from the web page last time
            true
        }
        Err(e) => {
            error!("กล้องเริ่มต้นไม่สำเร็จ: {e}");
            false
        }
    };

    let ip = wifi.lock().unwrap().wifi().sta_netif().get_ip_info()?.ip;
    let _web = http_server::start_web_server(wifi.clone(), store, cam_settings)?;
    let _stream = if camera_ok {
        Some(http_server::start_stream_server()?)
    } else {
        None
    };
    info!("เปิดเบราว์เซอร์ไปที่: http://{ip}/   (ตั้งค่า Wi-Fi: http://{ip}/wifi)");

    loop {
        FreeRtos::delay_ms(10_000);
    }
}
