//! Camera controls, like Espressif's CameraWebServer example:
//!   - `apply()`        change one sensor setting by name ("brightness", "framesize", ...)
//!   - `status_json()`  all current settings as JSON for the web page
//!   - `CameraSettings` remembers every change in flash (NVS) and re-applies it at boot
//!
//! The web page only knows setting *names*; this module is the one place that maps a
//! name to the C function in the camera driver.

use anyhow::{bail, Result};
use esp_idf_svc::{
    nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault},
    sys::{self as esp_idf_sys, camera},
};
use log::{info, warn};
use std::sync::{
    atomic::{AtomicI32, Ordering},
    Arc, Mutex,
};

/// Values the driver can't report back, so we remember them ourselves
static DRIVE: AtomicI32 = AtomicI32::new(0);
/// -1 = autofocus not available, 0 = off (lens holds position), 1 = continuous
static AF: AtomicI32 = AtomicI32::new(-1);

/// Settings saved in NVS, restored in this order.
/// xclk and framesize come first because they re-program the sensor's timing.
const SAVED: &[&str] = &[
    "xclk", "framesize", "quality", "brightness", "contrast", "saturation", "sharpness",
    "denoise", "special_effect", "awb", "awb_gain", "wb_mode", "aec", "aec2", "ae_level",
    "aec_value", "agc", "agc_gain", "gainceiling", "bpc", "wpc", "raw_gma", "lenc",
    "hmirror", "vflip", "dcw", "drive", "tx", "af",
];

fn sensor() -> Result<*mut camera::sensor_t> {
    let s = unsafe { camera::esp_camera_sensor_get() };
    if s.is_null() {
        bail!("กล้องยังไม่ได้เริ่มทำงาน");
    }
    Ok(s)
}

/// Change one setting on the running camera (not saved — see `CameraSettings::set`).
pub fn apply(var: &str, val: i32) -> Result<()> {
    let s = sensor()?;

    // Call a driver function pointer, e.g. call!(set_brightness, val).
    // The pointers are Option<fn> because not every sensor supports every feature.
    macro_rules! call {
        ($f:ident $(, $arg:expr)*) => {
            match unsafe { (*s).$f } {
                Some(f) => unsafe { f(s $(, $arg)*) },
                None => bail!("กล้องรุ่นนี้ไม่รองรับ '{var}'"),
            }
        };
    }
    let in_range = |lo: i32, hi: i32| -> Result<()> {
        if (lo..=hi).contains(&val) {
            Ok(())
        } else {
            bail!("{var} ต้องอยู่ระหว่าง {lo}..{hi}")
        }
    };

    let rc = match var {
        "framesize" => {
            in_range(0, camera::framesize_t_FRAMESIZE_UXGA as i32)?;
            call!(set_framesize, val as camera::framesize_t)
        }
        "quality" => { in_range(4, 63)?; call!(set_quality, val) }
        "brightness" => { in_range(-2, 2)?; call!(set_brightness, val) }
        "contrast" => { in_range(-2, 2)?; call!(set_contrast, val) }
        "saturation" => { in_range(-2, 2)?; call!(set_saturation, val) }
        "sharpness" => { in_range(-3, 3)?; call!(set_sharpness, val) }
        "denoise" => { in_range(0, 8)?; call!(set_denoise, val) }
        "special_effect" => { in_range(0, 6)?; call!(set_special_effect, val) }
        "wb_mode" => { in_range(0, 4)?; call!(set_wb_mode, val) }
        "ae_level" => { in_range(-2, 2)?; call!(set_ae_level, val) }
        "aec_value" => { in_range(0, 1200)?; call!(set_aec_value, val) }
        "agc_gain" => { in_range(0, 30)?; call!(set_agc_gain, val) }
        "gainceiling" => { in_range(0, 6)?; call!(set_gainceiling, val as camera::gainceiling_t) }
        "awb" => call!(set_whitebal, val),
        "awb_gain" => call!(set_awb_gain, val),
        "aec" => call!(set_exposure_ctrl, val),
        "aec2" => call!(set_aec2, val),
        "agc" => call!(set_gain_ctrl, val),
        "bpc" => call!(set_bpc, val),
        "wpc" => call!(set_wpc, val),
        "raw_gma" => call!(set_raw_gma, val),
        "lenc" => call!(set_lenc, val),
        "hmirror" => call!(set_hmirror, val),
        "vflip" => call!(set_vflip, val),
        "dcw" => call!(set_dcw, val),
        "colorbar" => call!(set_colorbar, val),

        // Camera master clock in MHz. Faster = more fps, but this board corrupts data
        // at high speed. Re-applying the frame size recomputes the sensor PLL for it.
        "xclk" => {
            in_range(4, 20)?;
            let rc = call!(set_xclk, camera::ledc_timer_t_LEDC_TIMER_0 as i32, val);
            if rc != 0 { rc } else { call!(set_framesize, (*s).status.framesize) }
        }
        // Pad drive strength 0..3 = 1x..4x (register 0x302C bits 7:6). See camera.rs.
        "drive" => {
            in_range(0, 3)?;
            let rc = call!(set_reg, 0x302C, 0xC0, val << 6);
            if rc == 0 { DRIVE.store(val, Ordering::Relaxed) }
            rc
        }
        // Wi-Fi max TX power in 0.25 dBm units (80 = 20 dBm)
        "tx" => { in_range(8, 84)?; unsafe { esp_idf_sys::esp_wifi_set_max_tx_power(val as i8) } }

        // Autofocus: 1 = continuous, 0 = stop (lens stays where it is)
        "af" => {
            if AF.load(Ordering::Relaxed) < 0 { bail!("ไม่มีระบบโฟกัสอัตโนมัติ") }
            af_command(if val != 0 { 0x04 } else { 0x06 })?; // 0x04 continuous, 0x06 pause
            AF.store((val != 0) as i32, Ordering::Relaxed);
            0
        }
        // Focus once now (blocks up to ~2 s while the lens moves)
        "af_trigger" => {
            if AF.load(Ordering::Relaxed) < 0 { bail!("ไม่มีระบบโฟกัสอัตโนมัติ") }
            af_command(0x03)?; // single focus
            AF.store(0, Ordering::Relaxed); // a single focus ends continuous mode
            0
        }
        _ => bail!("ไม่รู้จักการตั้งค่า '{var}'"),
    };
    if rc != 0 {
        bail!("ตั้ง {var}={val} ไม่สำเร็จ (rc={rc})");
    }
    Ok(())
}

/// Read a sensor register, or write it first when `write` is given (for experiments).
pub fn reg(addr: i32, write: Option<i32>) -> Result<i32> {
    let s = sensor()?;
    unsafe {
        if let Some(val) = write {
            let set = (*s).set_reg.ok_or_else(|| anyhow::anyhow!("no set_reg"))?;
            if set(s, addr, 0xFF, val) < 0 {
                bail!("เขียน 0x{addr:04X} ไม่สำเร็จ");
            }
        }
        let get = (*s).get_reg.ok_or_else(|| anyhow::anyhow!("no get_reg"))?;
        let v = get(s, addr, 0xFF);
        if v < 0 {
            bail!("อ่าน 0x{addr:04X} ไม่สำเร็จ");
        }
        Ok(v)
    }
}

/// Send a command to the OV5640 focus controller and wait until it is done.
/// We don't use the driver's af_trigger: it gives up after 2 s, but at our slow sensor
/// clock a focus takes ~4 s (measured).
fn af_command(cmd: i32) -> Result<()> {
    reg(0x3023, Some(0x01))?; // ACK = 1 ("busy")
    reg(0x3022, Some(cmd))?; //  command
    for _ in 0..80 {
        if reg(0x3023, None)? == 0 {
            return Ok(()); // controller clears ACK when done
        }
        esp_idf_svc::hal::delay::FreeRtos::delay_ms(100);
    }
    bail!("โฟกัสไม่เสร็จใน 8 วินาที")
}

/// Load the OV5640 autofocus firmware into the sensor (about 4 KB over I2C).
/// Harmless on fixed-focus modules: the firmware loads, the lens just doesn't move.
pub fn init_autofocus() {
    let Ok(s) = sensor() else { return };
    let Some(af_init) = (unsafe { (*s).af_init }) else {
        info!("ไดรเวอร์ไม่ได้เปิด autofocus (CONFIG_CAMERA_AF_SUPPORT)");
        return;
    };
    if unsafe { af_init(s, 5000) } == 0 {
        AF.store(0, Ordering::Relaxed);
        info!("โหลดเฟิร์มแวร์ autofocus สำเร็จ");
    } else {
        warn!("โหลดเฟิร์มแวร์ autofocus ไม่สำเร็จ");
    }
}

/// All settings as JSON, e.g. {"framesize":11,"quality":12,...}
pub fn status_json() -> String {
    let Ok(s) = sensor() else { return "{}".into() };
    let st = unsafe { (*s).status };

    let mut tx: i8 = 0;
    unsafe { esp_idf_sys::esp_wifi_get_max_tx_power(&mut tx) };

    let af = AF.load(Ordering::Relaxed);
    let (mut focused, mut af_raw) = (false, 0u8);
    if af >= 0 {
        if let Some(get) = unsafe { (*s).af_get_status } {
            let mut busy = false;
            unsafe { get(s, &mut af_raw, &mut focused, &mut busy) };
        }
    }

    format!(
        concat!(
            r#"{{"framesize":{},"quality":{},"brightness":{},"contrast":{},"saturation":{},"#,
            r#""sharpness":{},"denoise":{},"special_effect":{},"wb_mode":{},"awb":{},"awb_gain":{},"#,
            r#""aec":{},"aec2":{},"ae_level":{},"aec_value":{},"agc":{},"agc_gain":{},"#,
            r#""gainceiling":{},"bpc":{},"wpc":{},"raw_gma":{},"lenc":{},"hmirror":{},"#,
            r#""vflip":{},"dcw":{},"colorbar":{},"xclk":{},"drive":{},"tx":{},"af":{},"af_focused":{},"af_raw":{}}}"#
        ),
        st.framesize, st.quality, st.brightness, st.contrast, st.saturation,
        st.sharpness, st.denoise, st.special_effect, st.wb_mode, st.awb, st.awb_gain,
        st.aec, st.aec2, st.ae_level, st.aec_value, st.agc, st.agc_gain,
        st.gainceiling, st.bpc, st.wpc, st.raw_gma, st.lenc, st.hmirror,
        st.vflip, st.dcw, st.colorbar,
        unsafe { (*s).xclk_freq_hz } / 1_000_000,
        DRIVE.load(Ordering::Relaxed), tx, af, focused as u8, af_raw,
    )
}

/// Remembers camera settings in flash. Clone it freely — all clones share one NVS handle.
#[derive(Clone)]
pub struct CameraSettings(Arc<Mutex<EspNvs<NvsDefault>>>);

impl CameraSettings {
    pub fn new(partition: EspDefaultNvsPartition) -> Result<Self> {
        Ok(Self(Arc::new(Mutex::new(EspNvs::new(partition, "cam_cfg", true)?))))
    }

    /// Apply a setting and, if it worked, save it for the next boot
    pub fn set(&self, var: &str, val: i32) -> Result<()> {
        apply(var, val)?;
        if SAVED.contains(&var) {
            self.0.lock().unwrap().set_i32(var, val)?;
        }
        if var == "af_trigger" {
            self.0.lock().unwrap().set_i32("af", 0)?; // single focus ended continuous mode
        }
        Ok(())
    }

    /// Re-apply everything saved (call once after the camera starts)
    pub fn restore(&self) {
        let nvs = self.0.lock().unwrap();
        let mut restored = 0;
        for var in SAVED {
            if let Ok(Some(val)) = nvs.get_i32(var) {
                match apply(var, val) {
                    Ok(()) => restored += 1,
                    Err(e) => warn!("คืนค่า {var}={val} ไม่สำเร็จ: {e}"),
                }
            }
        }
        // Default XCLK 10 MHz: measured 0 corrupt frames with 1x drive (camera.rs starts
        // at 8 MHz so the sensor is detected reliably, then we speed up here)
        if !matches!(nvs.get_i32("xclk"), Ok(Some(_))) {
            if let Err(e) = apply("xclk", 10) {
                warn!("ตั้ง XCLK 10 MHz ไม่สำเร็จ: {e}");
            }
        }
        // Default for a module with autofocus: keep focusing continuously
        if AF.load(Ordering::Relaxed) == 0 && !matches!(nvs.get_i32("af"), Ok(Some(_))) {
            if let Err(e) = apply("af", 1) {
                warn!("เริ่มโฟกัสต่อเนื่องไม่สำเร็จ: {e} (สถานะ AF 0x{:02X})", reg(0x3029, None).unwrap_or(-1));
            }
        }
        info!("คืนค่าการตั้งค่ากล้องจากแฟลช {restored} รายการ");
    }

    /// Forget all saved settings (defaults come back after a reboot)
    pub fn reset(&self) -> Result<()> {
        let nvs = self.0.lock().unwrap();
        for var in SAVED {
            nvs.remove(var)?;
        }
        Ok(())
    }
}
