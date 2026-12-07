//! ก.2 ข้อความ: &str กับ String — cargo run --example a02_strings

// &'static str: ข้อความที่ฝังอยู่ในโปรแกรม (เหมือน INDEX_HTML = include_str!("index.html"))
const AP_SSID: &str = "ESP32-CAM-Setup";

fn main() {
    // &str = "ยืม" ข้อความคนอื่นมาดู (อ่านอย่างเดียว ไม่ต้องจองหน่วยความจำ)
    let uri: &str = "/control?var=quality&val=10";

    // String = เป็นเจ้าของข้อความ แก้/ต่อได้ (จองบน heap)
    let mut report = String::new();
    report.push_str("tx=78");
    report += "; drive=0";
    println!("{report}");

    // แปลงไปมา
    let owned: String = uri.to_owned(); //   &str -> String (สำเนา)
    let borrowed: &str = &owned; //          String -> &str (ยืม ไม่สำเนา)
    println!("{borrowed} ({} bytes)", borrowed.len());

    // format! = สร้าง String แบบ println!
    let len = 23_186;
    let header = format!("--frame\r\nContent-Type: image/jpeg\r\nContent-Length: {len}\r\n\r\n");
    print!("{header}");

    // ตัดข้อความ (ได้ &str ที่ชี้เข้าไปในข้อความเดิม)
    let query = uri.split_once('?').map(|(_, q)| q).unwrap_or("");
    println!("query = {query}");
    for kv in query.split('&') {
        if let Some((key, value)) = kv.split_once('=') {
            println!("  {key} -> {value}");
        }
    }

    // ข้อความภาษาไทยเป็น UTF-8: len() นับไบต์ ไม่ใช่ตัวอักษร
    let thai = "กล้อง";
    println!("'{thai}' = {} bytes, {} chars", thai.len(), thai.chars().count());

    // byte string และ raw string
    let ok: &[u8] = b"OK"; //                     ส่งด้วย write_all(b"OK")
    let json = r#"{"framesize":11,"quality":10}"#; // r#"..."# ไม่ต้อง escape เครื่องหมาย "
    println!("{ok:?} {json} ssid={AP_SSID}");

    // เทียบ/ค้นหา
    let name = "brightness";
    println!("starts with 'bright'? {}", name.starts_with("bright"));
    println!("hex '0x3029' = {}", i32::from_str_radix("0x3029".trim_start_matches("0x"), 16).unwrap());
}
