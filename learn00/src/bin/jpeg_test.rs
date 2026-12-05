//! JPEG capture test with the pin map found by cam_mapper.
//!
//! Run:  cargo run --bin jpeg_test
//!
//! Tries several XCLK frequencies / frame sizes and reports which ones give valid JPEGs.

use esp_idf_svc::{
    hal::delay::FreeRtos,
    log::EspLogger,
    sys::{self as esp, camera},
};
use log::{info, warn};

// Pin map measured by pin_finder + cam_mapper
const PIN_POWER: i32 = 5; // must be HIGH for the sensor to run
const PIN_XCLK: i32 = 15;
const PIN_SDA: i32 = 22;
const PIN_SCL: i32 = 23;
const PIN_VSYNC: i32 = 18;
const PIN_HREF: i32 = 36;
const PIN_PCLK: i32 = 26;
const PIN_D: [i32; 8] = [2, 14, 35, 12, 27, 33, 34, 39]; // D0..D7

fn config(xclk: i32, fmt: camera::pixformat_t, size: camera::framesize_t) -> camera::camera_config_t {
    camera::camera_config_t {
        pin_pwdn: -1,
        pin_reset: PIN_POWER, // driver pulses it LOW then leaves it HIGH
        pin_xclk: PIN_XCLK,
        __bindgen_anon_1: camera::camera_config_t__bindgen_ty_1 { pin_sccb_sda: PIN_SDA },
        __bindgen_anon_2: camera::camera_config_t__bindgen_ty_2 { pin_sccb_scl: PIN_SCL },
        pin_d0: PIN_D[0],
        pin_d1: PIN_D[1],
        pin_d2: PIN_D[2],
        pin_d3: PIN_D[3],
        pin_d4: PIN_D[4],
        pin_d5: PIN_D[5],
        pin_d6: PIN_D[6],
        pin_d7: PIN_D[7],
        pin_vsync: PIN_VSYNC,
        pin_href: PIN_HREF,
        pin_pclk: PIN_PCLK,
        xclk_freq_hz: xclk,
        ledc_timer: camera::ledc_timer_t_LEDC_TIMER_0,
        ledc_channel: camera::ledc_channel_t_LEDC_CHANNEL_0,
        pixel_format: fmt,
        frame_size: size,
        jpeg_quality: 12,
        fb_count: 1,
        fb_location: camera::camera_fb_location_t_CAMERA_FB_IN_PSRAM,
        grab_mode: camera::camera_grab_mode_t_CAMERA_GRAB_WHEN_EMPTY,
        ..Default::default()
    }
}

fn try_one(xclk: i32, size: camera::framesize_t, label: &str) -> bool {
    info!("--- JPEG {label} @ XCLK {} MHz", xclk / 1_000_000);
    let cfg = config(xclk, camera::pixformat_t_PIXFORMAT_JPEG, size);
    let err = unsafe { camera::esp_camera_init(&cfg) };
    if err != esp::ESP_OK {
        warn!("    init failed 0x{err:x}");
        return false;
    }
    let mut good = 0;
    for _ in 0..3 {
        let fb = unsafe { camera::esp_camera_fb_get() };
        if fb.is_null() {
            info!("    no frame");
            continue;
        }
        unsafe {
            let f = &*fb;
            let b = std::slice::from_raw_parts(f.buf, f.len);
            let ok = f.len > 500 && b[0] == 0xFF && b[1] == 0xD8 && b[f.len - 2..] == [0xFF, 0xD9];
            info!(
                "    frame {}x{} len={} start={:02X?} end={:02X?} -> {}",
                f.width,
                f.height,
                f.len,
                &b[..4.min(f.len)],
                &b[f.len.saturating_sub(2)..],
                if ok { "VALID JPEG" } else { "bad" }
            );
            if ok {
                good += 1;
            }
            camera::esp_camera_fb_return(fb);
        }
    }
    unsafe { camera::esp_camera_deinit() };
    FreeRtos::delay_ms(100);
    good > 0
}

fn main() {
    esp::link_patches();
    EspLogger::initialize_default();
    unsafe {
        esp::esp_log_level_set(c"gpio".as_ptr(), esp::esp_log_level_t_ESP_LOG_NONE);
    }
    info!("===== JPEG capture test =====");

    let sizes = [
        (camera::framesize_t_FRAMESIZE_QVGA, "QVGA 320x240"),
        (camera::framesize_t_FRAMESIZE_VGA, "VGA 640x480"),
        (camera::framesize_t_FRAMESIZE_SVGA, "SVGA 800x600"),
    ];
    let mut working = Vec::new();
    for xclk in [20_000_000, 10_000_000, 8_000_000] {
        for &(size, label) in &sizes {
            if try_one(xclk, size, label) {
                working.push(format!("{label} @ XCLK {} MHz", xclk / 1_000_000));
            }
        }
    }

    info!("================ SUMMARY ================");
    if working.is_empty() {
        warn!("No setting produced a valid JPEG");
    } else {
        for w in &working {
            info!("  WORKS: {w}");
        }
    }
    info!("Done.");
    loop {
        FreeRtos::delay_ms(10_000);
    }
}
