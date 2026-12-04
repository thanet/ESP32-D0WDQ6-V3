// fn main() {
//     // It is necessary to call this function once. Otherwise, some patches to the runtime
//     // implemented by esp-idf-sys might not link properly. See https://github.com/esp-rs/esp-idf-template/issues/71
//     esp_idf_svc::sys::link_patches();

//     // Bind the log crate to the ESP Logging facilities
//     esp_idf_svc::log::EspLogger::initialize_default();

//     log::info!("Hello, world!");
// }
mod camera;
mod http_server;
mod wifi;

use anyhow::Result;
use esp_idf_svc::{
    eventloop::EspSystemEventLoop,
    hal::{delay::FreeRtos, peripherals::Peripherals},
    log::EspLogger,
    nvs::EspDefaultNvsPartition,
    sys as esp_idf_sys,
    wifi::{BlockingWifi, EspWifi},
};
use log::info;

const WIFI_SSID: &str = "TrueEnjoy";
const WIFI_PASS: &str = "enjoy7777777777";

fn main() -> Result<()> {
    esp_idf_sys::link_patches();
    EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let sys_loop = EspSystemEventLoop::take()?;
    let nvs = EspDefaultNvsPartition::take()?;

    camera::init_camera()?;

    let mut esp_wifi = BlockingWifi::wrap(
        EspWifi::new(peripherals.modem, sys_loop.clone(), Some(nvs))?,
        sys_loop,
    )?;
    wifi::connect_wifi(&mut esp_wifi, WIFI_SSID, WIFI_PASS)?;

    let ip_info = esp_wifi.wifi().sta_netif().get_ip_info()?;
    info!("เปิดเบราว์เซอร์ไปที่: http://{}", ip_info.ip);

    let _server = http_server::start_stream_server()?;

    loop {
        FreeRtos::delay_ms(10_000);
    }
}
