//! ก.14 unsafe, raw pointer และการเรียกโค้ด C — cargo run --example a14_unsafe_ffi
//!
//! ไดรเวอร์กล้องเขียนด้วย C. Rust เห็นมันผ่าน "bindings" ที่สร้างอัตโนมัติ เช่น
//!     pub struct sensor_t { pub status: camera_status_t,
//!                           pub set_brightness: Option<unsafe extern "C" fn(*mut sensor_t, c_int) -> c_int>, ... }
//!     pub fn esp_camera_sensor_get() -> *mut sensor_t;
//! ตัวอย่างนี้จำลองโครงสร้างเดียวกัน ให้รันบน PC ได้

use std::ffi::c_int;

#[repr(C)] // จัดเรียงหน่วยความจำแบบ C
struct Status {
    brightness: i8,
}

#[repr(C)]
struct SensorT {
    status: Status,
    set_brightness: Option<unsafe extern "C" fn(*mut SensorT, c_int) -> c_int>,
}

// ฟังก์ชันสไตล์ C (ในของจริงอยู่ในไฟล์ .c ของไดรเวอร์)
unsafe extern "C" fn c_set_brightness(s: *mut SensorT, level: c_int) -> c_int {
    unsafe { (*s).status.brightness = level as i8 };
    0
}

// ไดรเวอร์คืน pointer ที่อาจเป็น null (เช่นกล้องยังไม่เริ่ม)
static mut SENSOR: SensorT = SensorT { status: Status { brightness: 0 }, set_brightness: Some(c_set_brightness) };
fn esp_camera_sensor_get(ready: bool) -> *mut SensorT {
    if ready { &raw mut SENSOR } else { std::ptr::null_mut() }
}

/// ห่อ unsafe ไว้ในฟังก์ชันที่ "ปลอดภัย": ตรวจทุกอย่างก่อน แล้วคืน Result
fn set_brightness(ready: bool, level: i32) -> Result<(), String> {
    let s = esp_camera_sensor_get(ready);
    if s.is_null() {
        return Err("กล้องยังไม่ได้เริ่มทำงาน".into()); //   1) ตรวจ null ก่อนใช้
    }
    let Some(f) = (unsafe { (*s).set_brightness }) else {
        return Err("ไม่รองรับ".into()); //                 2) ตรวจว่าไดรเวอร์มีฟังก์ชันนี้
    };
    let rc = unsafe { f(s, level) }; //                      3) เรียก C
    if rc != 0 {
        return Err(format!("rc={rc}")); //                   4) แปลงรหัส error ของ C เป็น Result
    }
    Ok(())
}

fn main() {
    // {:?} (Debug) escape สระ/วรรณยุกต์ไทยเป็นรหัส \u{..} — ข้อความสำหรับคนอ่านให้พิมพ์ด้วย {} (Display)
    let show = |r: Result<(), String>| match r {
        Ok(()) => "Ok".to_string(),
        Err(e) => format!("Err: {e}"),
    };
    println!("ก่อนเริ่มกล้อง: {}", show(set_brightness(false, 1)));
    println!("หลังเริ่มกล้อง: {}", show(set_brightness(true, 2)));
    let s = esp_camera_sensor_get(true);
    // as_ref(): *mut T -> Option<&T>  (null กลายเป็น None) — วิธีอ่าน pointer ที่ปลอดภัยขึ้น
    let b = unsafe { s.as_ref() }.map(|s| s.status.brightness);
    println!("brightness อ่านกลับ = {b:?}");

    // กฎของ unsafe:
    //  - unsafe ไม่ได้ปิดการตรวจทั้งหมด แค่อนุญาต 5 อย่าง เช่น อ่าน raw pointer, เรียกฟังก์ชัน unsafe/C
    //  - ทำให้ block unsafe เล็กที่สุด และห่อด้วยฟังก์ชันปลอดภัย (แบบ set_brightness ข้างบน)
    //  - เขียนคอมเมนต์ว่าทำไมถึงปลอดภัย
}
