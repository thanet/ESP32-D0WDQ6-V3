use anyhow::{bail, Result};
use esp_idf_svc::sys::{self as esp_idf_sys, camera};
use log::info;

// Camera pin map for board "OV5640 REV1.2.1" (ESP32-D0WDQ6-V3)
// Measured on hardware with src/bin/pin_finder.rs + src/bin/cam_mapper.rs (2026-12-05).
// NOTE: this is NOT the AI-Thinker pinout listed in Board_Spec.txt.
const PIN_POWER: i32 = 5; // must be HIGH for the sensor to run (driver uses it as RESET)
const PIN_XCLK: i32 = 15;
const PIN_SDA: i32 = 22;
const PIN_SCL: i32 = 23;
const PIN_VSYNC: i32 = 18;
const PIN_HREF: i32 = 36;
const PIN_PCLK: i32 = 26;
const PIN_D: [i32; 8] = [2, 14, 35, 12, 27, 33, 34, 39]; // D0..D7

// 20 MHz -> no valid JPEG at all, 10 MHz -> unreliable, 8 MHz -> reliable up to SVGA
// (verified with src/bin/jpeg_test.rs)
const XCLK_HZ: i32 = 8_000_000;

/// Start the camera. Resets the sensor first and retries, because after a watchdog
/// or software reset the sensor keeps its power and can be stuck mid-I2C transfer.
pub fn init_camera() -> Result<()> {
    const ATTEMPTS: u32 = 3;
    for attempt in 1..=ATTEMPTS {
        reset_sensor();
        match try_init() {
            Ok(()) => return Ok(()),
            Err(e) if attempt < ATTEMPTS => {
                log::warn!("{e} — รีเซ็ตกล้องแล้วลองใหม่ ({attempt}/{ATTEMPTS})");
                unsafe { camera::esp_camera_deinit() };
            }
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

/// Hold the sensor in reset, and free the I2C bus in case the sensor is
/// holding SDA low from a transfer that a reset cut off.
fn reset_sensor() {
    use esp_idf_svc::hal::delay::{Ets, FreeRtos};
    use esp_idf_sys::{gpio_mode_t_GPIO_MODE_INPUT_OUTPUT_OD as OPEN_DRAIN, gpio_mode_t_GPIO_MODE_OUTPUT as OUTPUT};
    unsafe {
        esp_idf_sys::gpio_reset_pin(PIN_POWER);
        esp_idf_sys::gpio_set_direction(PIN_POWER, OUTPUT);
        esp_idf_sys::gpio_set_level(PIN_POWER, 0);
        FreeRtos::delay_ms(200);
        esp_idf_sys::gpio_set_level(PIN_POWER, 1);
        FreeRtos::delay_ms(50);

        // I2C bus recovery: release SDA, clock SCL 9 times, then send a STOP
        for pin in [PIN_SDA, PIN_SCL] {
            esp_idf_sys::gpio_reset_pin(pin); // also enables the pull-up
            esp_idf_sys::gpio_set_direction(pin, OPEN_DRAIN);
            esp_idf_sys::gpio_set_level(pin, 1);
        }
        for _ in 0..9 {
            esp_idf_sys::gpio_set_level(PIN_SCL, 0);
            Ets::delay_us(10);
            esp_idf_sys::gpio_set_level(PIN_SCL, 1);
            Ets::delay_us(10);
        }
        esp_idf_sys::gpio_set_level(PIN_SDA, 0);
        Ets::delay_us(10);
        esp_idf_sys::gpio_set_level(PIN_SDA, 1); // SDA rising while SCL high = STOP
        Ets::delay_us(10);
    }
}

fn try_init() -> Result<()> {
    let config = camera::camera_config_t {
        pin_pwdn: -1,
        pin_reset: PIN_POWER,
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
        xclk_freq_hz: XCLK_HZ,
        ledc_timer: camera::ledc_timer_t_LEDC_TIMER_0,
        ledc_channel: camera::ledc_channel_t_LEDC_CHANNEL_0,
        pixel_format: camera::pixformat_t_PIXFORMAT_JPEG,
        // Frame buffers are sized for this frame size at init, so start at the largest
        // size the web page offers (UXGA) and switch down right after (below).
        frame_size: camera::framesize_t_FRAMESIZE_UXGA,
        jpeg_quality: 12,
        fb_count: 2,
        fb_location: camera::camera_fb_location_t_CAMERA_FB_IN_PSRAM,
        grab_mode: camera::camera_grab_mode_t_CAMERA_GRAB_LATEST,
        ..Default::default()
    };

    let err = unsafe { camera::esp_camera_init(&config) };
    if err != esp_idf_sys::ESP_OK {
        bail!("esp_camera_init ล้มเหลว รหัส: 0x{:x}", err);
    }

    // Weakest pad drive (1x). Stronger drive makes the sharp signal edges ring on this
    // board's camera wires: measured 0% corrupt frames at 1x vs ~50% at 3x/4x.
    // (register 0x302C bits[7:6] = output drive capability)
    unsafe {
        let sensor = camera::esp_camera_sensor_get();
        if let Some(set_reg) = sensor.as_ref().and_then(|s| s.set_reg) {
            set_reg(sensor, 0x302C, 0xC0, 0x00);
        }
        // Default stream size: SVGA 800x600 (camera_control may restore a saved size)
        if let Some(set_framesize) = sensor.as_ref().and_then(|s| s.set_framesize) {
            set_framesize(sensor, camera::framesize_t_FRAMESIZE_SVGA);
        }
    }
    info!("เริ่มต้นกล้อง OV5640 สำเร็จ (XCLK={} Hz)", XCLK_HZ);
    Ok(())
}

/// Stop the camera and hold the sensor in reset (GPIO5 LOW).
///
/// Why: GPIO12 is camera D3 *and* the ESP32 flash-voltage strapping pin. If the sensor
/// drives D3 HIGH at the moment of reset, the chip selects 1.8 V flash and fails to boot.
/// Call this before any restart.
pub fn power_off() {
    unsafe {
        camera::esp_camera_deinit();
        esp_idf_sys::gpio_reset_pin(PIN_POWER);
        esp_idf_sys::gpio_set_direction(PIN_POWER, esp_idf_sys::gpio_mode_t_GPIO_MODE_OUTPUT);
        esp_idf_sys::gpio_set_level(PIN_POWER, 0);
    }
}

/// Safe reboot: camera off first (see `power_off`), then restart.
pub fn restart() -> ! {
    power_off();
    esp_idf_svc::hal::delay::FreeRtos::delay_ms(50);
    unsafe { esp_idf_sys::esp_restart() }
}
