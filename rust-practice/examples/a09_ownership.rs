//! ก.9 Ownership และ Borrowing — หัวใจของ Rust — cargo run --example a09_ownership
//!
//! กฎ 3 ข้อ:
//!  1. ทุกค่ามีเจ้าของคนเดียว
//!  2. เจ้าของออกจาก scope → ค่าถูกทำลาย (คืนหน่วยความจำ / ปิดอุปกรณ์) ทันที
//!  3. ยืมได้: อ่าน (&) กี่คนก็ได้  หรือ  แก้ (&mut) ได้คนเดียว — ไม่พร้อมกัน

struct Server {
    port: u16,
}

// Drop = โค้ดที่รันตอนค่าถูกทำลาย (EspHttpServer ใช้ปิดเซิร์ฟเวอร์)
impl Drop for Server {
    fn drop(&mut self) {
        println!("  [server :{} ถูกปิด]", self.port);
    }
}

fn start(port: u16) -> Server {
    println!("  [server :{port} เริ่ม]");
    Server { port }
}

fn print_len(s: &str) {
    //                    ยืมอ่าน: ไม่ได้เป็นเจ้าของ เรียกเสร็จ เจ้าของเดิมยังใช้ต่อได้
    println!("len = {}", s.len());
}

fn add_suffix(s: &mut String) {
    //                    ยืมแก้
    s.push_str("-2");
}

fn take(s: String) {
    //                    รับความเป็นเจ้าของ (move): s ถูกทำลายเมื่อฟังก์ชันจบ
    println!("took '{s}'");
}

fn main() {
    // ---- move ----
    let a = String::from("ESP32-CAM");
    let b = a; //                         ย้ายเจ้าของจาก a ไป b
    // println!("{a}");                    ❌ E0382: borrow of moved value: `a`
    println!("b = {b}");

    // ชนิดเล็กๆ (ตัวเลข, bool) เป็น Copy: คัดลอกแทนการย้าย
    let x = 5;
    let y = x;
    println!("x={x} y={y} (ใช้ได้ทั้งคู่)");

    // ---- borrow ----
    let mut name = String::from("cam");
    print_len(&name); //                  ยืมอ่าน
    add_suffix(&mut name); //             ยืมแก้
    println!("name = {name}");
    take(name.clone()); //                ส่งสำเนาไป ตัวเดิมยังอยู่
    take(name); //                        ส่งตัวจริงไป
    // println!("{name}");                 ❌ ถูกย้ายไปแล้ว

    // ---- อ่านหลายคน หรือ แก้คนเดียว ----
    let mut frames = vec![1, 2, 3];
    let first = &frames[0];
    // frames.push(4);                     ❌ E0502: ยังมีคนยืมอ่าน (first) อยู่ แก้ไม่ได้
    println!("first = {first}"); //       หลังบรรทัดนี้ first ไม่ถูกใช้อีก = คืนการยืมแล้ว
    frames.push(4); //                    ✅ ตอนนี้แก้ได้
    println!("frames = {frames:?}");

    // ---- scope และ Drop: ทำไม main.rs ต้องเก็บ _web ไว้ ----
    println!("ไม่เก็บไว้ในตัวแปร:");
    start(80); //                         ค่าไม่มีเจ้าของ → ถูกปิดทันที!
    println!("เก็บไว้ในตัวแปร:");
    let _web = start(81);
    {
        let _temp = start(82);
        println!("  ...อยู่ใน block");
    } //                                  _temp ถูกปิดตรงนี้
    println!("main ใกล้จบ (บน ESP32 ใช้ loop เพื่อไม่ให้ main จบ)");
} //                                      _web ถูกปิดตรงนี้
