use anyhow::{bail, Result};
use esp_idf_svc::sys as esp_idf_sys;
use log::info;

// ผังขา Pinout สำหรับบอร์ด OV5640 REV1.2.1 (ESP32-D0WDQ6-V3)[cite: 2, 3]
pub fn init_camera() -> Result<()> {
    let camera_config = esp_idf_sys::camera_config_t {
        pin_pwdn: 32,
        pin_reset: -1,
        pin_xclk: 0,
        __bindgen_anon_1: esp_idf_sys::camera_config_t__bindgen_ty_1 { pin_sccb_sda: 26 },
        __bindgen_anon_2: esp_idf_sys::camera_config_t__bindgen_ty_2 { pin_sccb_scl: 27 },
        pin_d7: 35,
        pin_d6: 34,
        pin_d5: 39,
        pin_d4: 36,
        pin_d3: 21,
        pin_d2: 19,
        pin_d1: 18,
        pin_d0: 5,
        pin_vsync: 25,
        pin_href: 23,
        pin_pclk: 22,
        xclk_freq_hz: 20_000_000,
        ledc_timer: esp_idf_sys::ledc_timer_t_LEDC_TIMER_0,
        ledc_channel: esp_idf_sys::ledc_channel_t_LEDC_CHANNEL_0,
        pixel_format: esp_idf_sys::pixformat_t_PIXFORMAT_JPEG,
        frame_size: esp_idf_sys::framesize_t_FRAMESIZE_SVGA,
        jpeg_quality: 14,
        fb_count: 2,
        fb_location: esp_idf_sys::camera_fb_location_t_CAMERA_FB_IN_PSRAM,
        grab_mode: esp_idf_sys::camera_grab_mode_t_CAMERA_GRAB_LATEST,
        ..Default::default()
    };

    let err = unsafe { esp_idf_sys::esp_camera_init(&camera_config) };
    if err != esp_idf_sys::ESP_OK {
        bail!("esp_camera_init ล้มเหลว รหัส: 0x{:x}", err);
    }

    info!("เริ่มต้นกล้อง OV5640 สำเร็จ");
    Ok(())
}
