//! ก.16 การออกแบบ error — cargo run --example a16_errors

use std::fmt;

/// error ของเราเอง: enum บอกได้ชัดว่าพลาดเพราะอะไร
#[derive(Debug)]
enum CameraError {
    NotStarted,
    Unsupported(&'static str),
    Driver { op: &'static str, code: i32 },
}

// Display = ข้อความสำหรับคนอ่าน
impl fmt::Display for CameraError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            CameraError::NotStarted => write!(f, "กล้องยังไม่ได้เริ่มทำงาน"),
            CameraError::Unsupported(what) => write!(f, "ไม่รองรับ {what}"),
            CameraError::Driver { op, code } => write!(f, "{op} ล้มเหลว รหัส 0x{code:x}"),
        }
    }
}
// ทำให้เป็น error มาตรฐาน → ใช้กับ anyhow และ ? ได้
impl std::error::Error for CameraError {}

fn esp_camera_init(xclk_mhz: u32) -> Result<(), CameraError> {
    match xclk_mhz {
        0 => Err(CameraError::NotStarted),
        20 => Err(CameraError::Driver { op: "esp_camera_init", code: 0x106 }),
        _ => Ok(()),
    }
}

fn set_zoom() -> Result<(), CameraError> {
    Err(CameraError::Unsupported("zoom"))
}

/// anyhow::Result: รวม error หลายชนิดได้ และแนบ context เพิ่มได้ (ใช้ในโปรเจกต์ learn00)
fn start(xclk_mhz: u32) -> anyhow::Result<()> {
    use anyhow::Context;
    esp_camera_init(xclk_mhz).with_context(|| format!("เริ่มกล้องที่ {xclk_mhz} MHz"))?;
    let port: u16 = "80".parse()?; //    ParseIntError ก็แปลงเป็น anyhow ได้ด้วย ?
    println!("camera ok, web on :{port}");
    Ok(())
}

fn main() {
    // จัดการ error ของเราเองแบบแยกกรณี
    for mhz in [10, 20, 0] {
        match esp_camera_init(mhz) {
            Ok(()) => println!("{mhz} MHz: ok"),
            Err(CameraError::Driver { code: 0x106, .. }) => println!("{mhz} MHz: 0x106 → ตรวจผังขา/XCLK"),
            Err(e) => println!("{mhz} MHz: {e}"),
        }
    }
    println!("{}", set_zoom().unwrap_err());

    // anyhow: พิมพ์ห่วงโซ่สาเหตุ
    if let Err(e) = start(20) {
        println!("error: {e:#}"); //       เริ่มกล้องที่ 20 MHz: esp_camera_init ล้มเหลว รหัส 0x106
    }
    start(10).unwrap();

    // เลือกใช้อะไรเมื่อไร:
    //   ?           ส่งต่อให้ผู้เรียกตัดสินใจ (ใช้บ่อยที่สุด)
    //   match       จัดการแต่ละกรณีเอง (เช่น กล้องเสียแต่ให้เว็บตั้งค่า Wi-Fi ยังทำงาน)
    //   unwrap()    เฉพาะที่พิสูจน์ได้ว่าไม่พัง — บน ESP32 panic = รีบูต
}
