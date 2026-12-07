//! ก.4 ฟังก์ชันและการควบคุมลำดับ — cargo run --example a04_control_flow

/// ฟังก์ชัน: ระบุชนิดพารามิเตอร์และค่าที่คืนเสมอ
/// บรรทัดสุดท้ายที่ "ไม่มี ;" คือค่าที่คืน
fn avg_kb(bytes: usize, frames: u32) -> usize {
    if frames == 0 {
        return 0; // คืนก่อนกำหนดด้วย return
    }
    bytes / frames as usize / 1024 // ไม่มี ; = ค่าที่คืน
}

/// -> ! = ไม่มีวันคืนค่า (เช่น camera::restart() ที่รีบูตบอร์ด)
#[allow(dead_code)]
fn halt() -> ! {
    panic!("รีบูต");
}

fn main() {
    // if เป็น expression: ได้ค่าออกมา
    let rssi = -46;
    let quality = if rssi > -55 { "ดีมาก" } else if rssi > -70 { "พอใช้" } else { "อ่อน" };
    println!("RSSI {rssi} dBm = {quality}");
    println!("avg = {} KB", avg_kb(190_000, 8));

    // for กับช่วงตัวเลข: 1..=5 รวม 5, 1..5 ไม่รวม 5 (เหมือน connect_with_retry)
    const ATTEMPTS: u32 = 5;
    for attempt in 1..=ATTEMPTS {
        let ok = attempt == 3; // สมมติว่าครั้งที่ 3 ต่อติด
        println!("ต่อ Wi-Fi ครั้งที่ {attempt}/{ATTEMPTS}: {}", if ok { "สำเร็จ" } else { "ล้มเหลว" });
        if ok {
            break;
        }
    }

    // loop + break พร้อมค่า (เหมือนหา SOS ใน jpeg_ok)
    let data = [0xFFu8, 0xD8, 0xFF, 0xDB, 0x00, 0x04, 0xAA, 0xBB, 0xFF, 0xDA, 0x00, 0x02, 0x11];
    let mut i = 2;
    let start = loop {
        if i + 4 > data.len() {
            break None;
        }
        let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        if data[i + 1] == 0xDA {
            break Some(i + 2 + len); // loop คืนค่านี้ไปที่ start
        }
        i += 2 + len;
    };
    println!("compressed data starts at {start:?}");

    // while: วนจนเงื่อนไขเป็นเท็จ (exponential backoff ใน wifi.rs)
    let mut backoff = 5;
    while backoff < 60 {
        print!("{backoff}s ");
        backoff = (backoff * 2).min(60);
    }
    println!("-> {backoff}s (สูงสุด)");

    // block { } ก็เป็น expression
    let force_setup = {
        let button_pressed = false; // ตัวแปรนี้อยู่แค่ใน block
        button_pressed
    };
    println!("force_setup = {force_setup}");

    // label: break ออกจาก loop ชั้นนอก
    'outer: for sda in [21, 22] {
        for scl in [22, 23] {
            if sda != scl && sda == 22 && scl == 23 {
                println!("พบกล้อง SDA={sda} SCL={scl}");
                break 'outer;
            }
        }
    }
}
