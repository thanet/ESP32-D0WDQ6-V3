//! ก.11 Trait และ Generic — "สัญญา" ว่าชนิดนี้ทำอะไรได้ — cargo run --example a11_traits
//!
//! IoT: มีเซนเซอร์หลายรุ่น แต่โค้ดหลักอยากเรียกแบบเดียวกัน → ใช้ trait

use anyhow::Result;
use std::fmt;

/// สัญญา: อะไรก็ตามที่เป็น Sensor ต้องมี name() และ read()
trait Sensor {
    fn name(&self) -> &str;
    fn read(&mut self) -> Result<f32>;

    /// method ที่มีโค้ดให้แล้ว (default) — ชนิดที่ implement จะได้ไปฟรี
    fn read_or(&mut self, fallback: f32) -> f32 {
        self.read().unwrap_or(fallback)
    }
}

struct Sht30 {
    calls: u32,
}
impl Sensor for Sht30 {
    fn name(&self) -> &str {
        "SHT30 อุณหภูมิ"
    }
    fn read(&mut self) -> Result<f32> {
        self.calls += 1;
        Ok(30.0 + self.calls as f32 * 0.5)
    }
}

struct LightSensor;
impl Sensor for LightSensor {
    fn name(&self) -> &str {
        "แสง"
    }
    fn read(&mut self) -> Result<f32> {
        anyhow::bail!("I2C timeout")
    }
}

/// generic: ใช้กับ "T ชนิดใดก็ได้ที่เป็น Sensor" — คอมไพเลอร์สร้างโค้ดแยกให้แต่ละชนิด (เร็ว)
fn log_reading<T: Sensor>(sensor: &mut T) {
    match sensor.read() {
        Ok(v) => println!("{}: {v:.1}", sensor.name()),
        Err(e) => println!("{}: error {e}", sensor.name()),
    }
}

/// trait มาตรฐาน: Display = กำหนดว่าพิมพ์ด้วย {} แล้วออกมาเป็นอย่างไร
struct Ip([u8; 4]);
impl fmt::Display for Ip {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [a, b, c, d] = self.0;
        write!(f, "{a}.{b}.{c}.{d}")
    }
}

fn main() {
    let mut t = Sht30 { calls: 0 };
    let mut l = LightSensor;
    log_reading(&mut t);
    log_reading(&mut l);
    println!("แสง (ค่าสำรอง) = {}", l.read_or(-1.0));

    // dyn Trait: เก็บเซนเซอร์ต่างชนิดในลิสต์เดียวกัน (ตัดสินใจตอนรัน)
    let mut sensors: Vec<Box<dyn Sensor>> = vec![Box::new(Sht30 { calls: 10 }), Box::new(LightSensor)];
    for s in sensors.iter_mut() {
        // println!("[{}] {:?}", s.name(), s.read());   ❌ E0502: name() ยืมอ่าน + read() ยืมแก้ ในคำสั่งเดียว
        let value = s.read().map_err(|e| e.to_string()); // ✅ อ่านค่าก่อน (การยืมแก้จบตรงนี้)
        println!("[{}] {value:?}", s.name());
    }

    println!("IP = {}", Ip([192, 168, 1, 49]));

    // trait ที่เจอในโปรเจกต์:
    //   Clone  (.clone())            Debug (พิมพ์ {:?})       Default (::default())
    //   Write  (resp.write_all(..))  Drop  (ปิดเซิร์ฟเวอร์)    Send/Sync (ส่งข้าม thread ได้)
}
