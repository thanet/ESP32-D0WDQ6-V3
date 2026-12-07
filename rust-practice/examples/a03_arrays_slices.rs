//! ก.3 array, slice, Vec — cargo run --example a03_arrays_slices

const PIN_D: [i32; 8] = [2, 14, 35, 12, 27, 33, 34, 39]; // array: ขนาดตายตัว รู้ตอนคอมไพล์

/// slice (&[u8]) = "มุมมอง" ไปยังส่วนหนึ่งของ array/Vec โดยไม่คัดลอก
/// ฟังก์ชันจริงใน http_server.rs ใช้ &[u8] เพราะรับได้ทั้ง array, Vec และบัฟเฟอร์จากกล้อง
fn starts_like_jpeg(b: &[u8]) -> bool {
    b.len() >= 2 && b[0] == 0xFF && b[1] == 0xD8
}

fn ends_like_jpeg(b: &[u8]) -> bool {
    b.ends_with(&[0xFF, 0xD9])
}

fn main() {
    println!("D0={} D7={} count={}", PIN_D[0], PIN_D[7], PIN_D.len());
    // PIN_D[8]  -> panic: index out of bounds (บน ESP32 = รีบูต!) ใช้ .get() ถ้าไม่แน่ใจ
    println!("get(8) = {:?}", PIN_D.get(8));

    for (bit, pin) in PIN_D.iter().enumerate() {
        print!("D{bit}=GPIO{pin} ");
    }
    println!();

    // array ที่จองเป็นศูนย์ไว้ก่อน (เหมือน buf ใน wifi_store.rs)
    let mut buf = [0u8; 33];
    buf[0] = b'A';
    println!("buf[0..3] = {:?}", &buf[0..3]);

    // Vec = array ที่โตได้ (อยู่บน heap)
    let mut frame: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE0];
    frame.extend_from_slice(&[0x12, 0x34, 0x56]);
    frame.push(0xFF);
    frame.push(0xD9);
    println!("frame {} bytes: {:02X?}", frame.len(), frame);

    // ส่ง Vec เข้าฟังก์ชันที่รับ slice: &frame แปลงเป็น &[u8] ให้อัตโนมัติ
    println!("SOI? {} EOI? {}", starts_like_jpeg(&frame), ends_like_jpeg(&frame));

    // ตัด slice ด้วยช่วง
    let header = &frame[..4]; //  ตั้งแต่ต้นถึงก่อน 4
    let body = &frame[4..]; //    ตั้งแต่ 4 ถึงท้าย
    println!("header {header:02X?} body {body:02X?}");

    // อ่านตัวเลข 2 ไบต์แบบ big-endian (ความยาว segment ใน JPEG)
    let seg = [0x00u8, 0x11];
    println!("segment length = {}", u16::from_be_bytes([seg[0], seg[1]]));

    // หาตำแหน่ง
    let pos = frame.windows(2).position(|w| w == [0xFF, 0xD9]);
    println!("EOI at {pos:?}");
}
