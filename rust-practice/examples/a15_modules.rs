//! ก.15 Module, pub, use — cargo run --example a15_modules
//!
//! ในโปรเจกต์จริงแต่ละ module คือไฟล์: `mod camera;` ใน main.rs = อ่านไฟล์ camera.rs
//! ตัวอย่างนี้เขียน module ไว้ในไฟล์เดียวด้วย mod name { ... } เพื่อให้เห็นภาพ

mod camera {
    const XCLK_HZ: u32 = 10_000_000; //    ไม่มี pub = ใช้ได้เฉพาะใน module นี้

    pub fn init() -> Result<(), String> {
        println!("camera init @ {} MHz", XCLK_HZ / 1_000_000);
        reset_sensor(); //                  เรียกฟังก์ชันภายในได้
        Ok(())
    }

    fn reset_sensor() {
        println!("  reset sensor (ฟังก์ชันภายใน)");
    }

    // module ซ้อนได้
    pub mod control {
        pub fn apply(var: &str, val: i32) {
            println!("set {var} = {val}");
            super::reset_sensor(); //       super = module แม่
        }
    }
}

mod wifi_store {
    #[derive(Debug)]
    pub struct WifiCredentials {
        pub ssid: String, //          field ก็ต้อง pub ถึงจะเข้าถึงจากข้างนอกได้
        password: String, //          ซ่อนไว้: ข้างนอกอ่านไม่ได้
    }
    impl WifiCredentials {
        pub fn new(ssid: &str, password: &str) -> Self {
            Self { ssid: ssid.into(), password: password.into() }
        }
        pub fn has_password(&self) -> bool {
            !self.password.is_empty()
        }
    }
}

// use = ตั้งชื่อย่อ
use camera::control::apply;
use wifi_store::WifiCredentials;

fn main() {
    camera::init().unwrap();
    apply("quality", 10);
    // camera::reset_sensor();            ❌ E0603: function `reset_sensor` is private

    let c = WifiCredentials::new("MyHome", "secret");
    println!("ssid={} has_password={}", c.ssid, c.has_password());
    // println!("{}", c.password);        ❌ E0616: field `password` is private
}
