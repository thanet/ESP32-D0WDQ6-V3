//! ก.5 match และ pattern — cargo run --example a05_match

/// เหมือนลูปตรวจ JPEG ใน http_server.rs::jpeg_ok
fn classify_marker(next: u8) -> &'static str {
    match next {
        0x00 => "ไบต์ FF ธรรมดา (stuffed)",
        0xD0..=0xD7 => "restart marker", //  ช่วงค่า
        0xFF => "fill byte",
        0xD9 => "จบภาพ (EOI)",
        _ => "❌ marker ผิด = บิตพลิก", //    _ = อย่างอื่นทั้งหมด (match ต้องครอบคลุมทุกกรณี)
    }
}

fn main() {
    for b in [0x00, 0xD3, 0xD9, 0x42] {
        println!("FF {b:02X}: {}", classify_marker(b));
    }

    // match กับข้อความ (เหมือน camera_control::apply)
    for var in ["brightness", "hmirror", "zoom"] {
        let msg = match var {
            "brightness" | "contrast" | "saturation" => "ช่วง -2..2", // | = หลายค่า
            "hmirror" | "vflip" => "0 หรือ 1",
            other => {
                println!("  ไม่รู้จัก '{other}'"); //   จับค่าไว้ในชื่อตัวแปร
                "?"
            }
        };
        println!("{var}: {msg}");
    }

    // match ทูเพิล (เหมือน main.rs: ตัดสินใจต่อ Wi-Fi หรือเข้าโหมดตั้งค่า)
    let saved: Option<&str> = Some("MyHome");
    for force_setup in [false, true] {
        let action = match (saved, force_setup) {
            (Some(ssid), false) => format!("ต่อ Wi-Fi '{ssid}'"),
            _ => "เปิดหน้าตั้งค่า".to_string(),
        };
        println!("force_setup={force_setup}: {action}");
    }

    // guard: if เพิ่มเงื่อนไข (เหมือน init_camera ที่ลองใหม่ 3 ครั้ง)
    const ATTEMPTS: u32 = 3;
    for attempt in 1..=ATTEMPTS {
        let result: Result<(), &str> = Err("0x106");
        match result {
            Ok(()) => println!("สำเร็จ"),
            Err(e) if attempt < ATTEMPTS => println!("ครั้งที่ {attempt}: {e} → ลองใหม่"),
            Err(e) => println!("ครั้งที่ {attempt}: {e} → ยอมแพ้"),
        }
    }

    // matches! = ถามว่าตรง pattern ไหม ได้ bool
    let rc: Result<Option<i32>, ()> = Ok(Some(10));
    println!("มีค่าบันทึกไว้? {}", matches!(rc, Ok(Some(_))));

    // แยกส่วน struct ด้วย pattern
    struct Frame {
        width: u32,
        height: u32,
    }
    let f = Frame { width: 800, height: 600 };
    match f {
        Frame { width: 1600, .. } => println!("UXGA"),
        Frame { width, height } if width * height > 500_000 => println!("ใหญ่: {width}x{height}"),
        Frame { width, height } => println!("เล็ก: {width}x{height}"),
    }
}
