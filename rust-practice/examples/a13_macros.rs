//! ก.13 Macro — โค้ดที่เขียนโค้ด — cargo run --example a13_macros
//!
//! ชื่อที่ลงท้ายด้วย ! คือ macro: println!, format!, vec!, info!, bail!, include_str!
//! macro ทำงานตอนคอมไพล์: รับโค้ดเข้าไป แล้วขยายเป็นโค้ดอื่น

/// macro ง่ายที่สุด: แทนที่ข้อความ
macro_rules! log_info {
    ($($arg:tt)*) => {
        println!("I (main) {}", format!($($arg)*))
    };
}

/// เหมือน call! ใน camera_control.rs:
///   $f:ident        = รับ "ชื่อ" (identifier) เช่น set_brightness
///   $(, $a:expr)*   = รับ ", นิพจน์" ซ้ำได้ 0 ครั้งขึ้นไป
macro_rules! call {
    ($sensor:expr, $f:ident $(, $a:expr)*) => {
        match $sensor.$f {
            Some(f) => f($($a),*),
            None => {
                println!("ไม่รองรับ {}", stringify!($f)); // stringify! = แปลงชื่อเป็นข้อความ
                -1
            }
        }
    };
}

/// โครงสร้างแบบไดรเวอร์ C: ฟังก์ชันเก็บเป็น Option<fn>
struct Sensor {
    set_brightness: Option<fn(i32) -> i32>,
    set_zoom: Option<fn(i32) -> i32>,
}

fn brightness(level: i32) -> i32 {
    println!("  brightness = {level}");
    0
}

fn main() {
    log_info!("XCLK = {} MHz", 10);

    let s = Sensor { set_brightness: Some(brightness), set_zoom: None };
    let rc1 = call!(s, set_brightness, 1);
    let rc2 = call!(s, set_zoom, 2);
    println!("rc = {rc1}, {rc2}");

    // macro มาตรฐานที่ควรรู้
    let v = vec![1, 2, 3]; //                       สร้าง Vec
    let s = format!("{:?}", v); //                  สร้าง String
    assert!(v.len() == 3, "ต้องมี 3 ตัว"); //       ตรวจเงื่อนไข ผิด = panic
    assert_eq!(s, "[1, 2, 3]");
    let file = file!(); //                          ชื่อไฟล์ตอนคอมไพล์
    println!("{s} from {file}:{}", line!());
    // include_str!("index.html")  ฝังไฟล์ทั้งไฟล์เข้าโปรแกรมตอนคอมไพล์ (ใช้ใน http_server.rs)
    // concat!("a", "b")           ต่อข้อความตอนคอมไพล์ (ใช้ใน status_json)
    // todo!() / unimplemented!()  ที่ว่างไว้ทำทีหลัง (panic ถ้าถูกเรียก)
}
