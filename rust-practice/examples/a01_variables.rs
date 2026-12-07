//! ก.1 ตัวแปรและชนิดข้อมูล — cargo run --example a01_variables

const PIN_XCLK: i32 = 15; // const: ต้องระบุชนิดเสมอ, ใช้ได้ทั้งโปรแกรม
const XCLK_HZ: u32 = 10_000_000; // _ คั่นหลักให้อ่านง่าย

fn main() {
    // let = ค่าคงที่ (แก้ไม่ได้) โดยปริยาย
    let ssid = "MyHome";
    // ssid = "Other";            // ❌ error: cannot assign twice to immutable variable

    // mut = แก้ได้
    let mut attempt = 1;
    attempt += 1;
    println!("ssid={ssid}, attempt={attempt}");

    // ชนิดข้อมูลพื้นฐาน (Rust เดาชนิดให้ได้ แต่ระบุเองก็ได้)
    let pin: i32 = PIN_XCLK; //      จำนวนเต็มมีเครื่องหมาย 32 บิต (ขา GPIO ใน ESP-IDF)
    let byte: u8 = 0xFF; //          0..255 — ข้อมูลภาพ/รีจิสเตอร์
    let addr: u16 = 0x302C; //       เลขฐาน 16 — ที่อยู่รีจิสเตอร์ OV5640
    let len: usize = 23_186; //      ขนาด/ดัชนี (ขนาดภาพ JPEG)
    let temp: f32 = 31.5; //         ทศนิยม
    let connected: bool = true;
    println!("pin={pin} byte={byte} addr=0x{addr:04X} len={len} temp={temp} connected={connected}");

    // แปลงชนิดด้วย as  (เหมือน /control?var=tx: หน่วย 0.25 dBm)
    let tx_quarter_dbm: i8 = 78;
    let dbm = tx_quarter_dbm as f32 / 4.0;
    println!("tx {tx_quarter_dbm} = {dbm:.1} dBm, XCLK = {} MHz", XCLK_HZ / 1_000_000);

    // shadowing: ใช้ชื่อเดิม สร้างตัวแปรใหม่ (เปลี่ยนชนิดได้)
    let val = "3"; //               &str จาก URL
    let val: i32 = val.parse().unwrap(); // ตอนนี้เป็น i32
    println!("val+1 = {}", val + 1);

    // การจัดการบิต: ตั้งแรงขับขากล้อง = บิต 7:6 ของรีจิสเตอร์ 0x302C
    let drive = 2; //               0..3 = 1x..4x
    let mask: u8 = 0xC0; //         1100_0000
    let bits = ((drive & 3) << 6) as u8;
    let old_reg: u8 = 0b0000_0010; // สมมติค่าเดิม (บิตอื่นต้องคงไว้)
    let new_reg = (old_reg & !mask) | bits;
    println!("reg 0x302C: {old_reg:08b} -> {new_reg:08b}");

    // ล้นค่า: u8 มีแค่ 0..255 ใช้ฟังก์ชันที่บอกชัดว่าจะทำอย่างไร
    let x: u8 = 250;
    println!("checked {:?}, wrapping {}, saturating {}", x.checked_add(10), x.wrapping_add(10), x.saturating_add(10));

    // tuple: รวมหลายค่า
    let (frames, bytes) = (8u32, 190_000usize);
    println!("avg {} KB/frame", bytes / frames as usize / 1024);
}
