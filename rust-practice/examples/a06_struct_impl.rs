//! ก.6 struct และ impl — cargo run --example a06_struct_impl

/// struct ธรรมดา: กลุ่มข้อมูลที่มีชื่อ (เหมือน wifi_store::WifiCredentials)
/// derive = ให้คอมไพเลอร์เขียนโค้ดให้: Debug (พิมพ์ด้วย {:?}), Clone (.clone()), PartialEq (==)
#[derive(Debug, Clone, PartialEq)]
struct WifiCredentials {
    ssid: String,
    password: String,
}

impl WifiCredentials {
    /// associated function (ไม่มี self) — เรียกด้วย WifiCredentials::new(...)
    /// ธรรมเนียม: ตัวสร้างชื่อ new และคืน Self
    fn new(ssid: &str, password: &str) -> Self {
        Self { ssid: ssid.to_owned(), password: password.to_owned() }
    }

    /// method อ่านอย่างเดียว: &self
    fn is_open(&self) -> bool {
        self.password.is_empty()
    }

    /// method ที่แก้ค่า: &mut self
    fn forget(&mut self) {
        self.ssid.clear();
        self.password.clear();
    }
}

/// tuple struct: field ไม่มีชื่อ เข้าถึงด้วย .0 (เหมือน WifiStore(Arc<Mutex<EspNvs>>))
struct Celsius(f32);

/// struct นับสถิติสตรีม (เหมือนตัวแปรใน start_stream_server)
#[derive(Default, Debug)]
struct StreamStats {
    frames: u32,
    bytes: usize,
    corrupt: u32,
}

impl StreamStats {
    fn add(&mut self, len: usize, ok: bool) {
        if ok {
            self.frames += 1;
            self.bytes += len;
        } else {
            self.corrupt += 1;
        }
    }
    fn avg_kb(&self) -> usize {
        if self.frames == 0 { 0 } else { self.bytes / self.frames as usize / 1024 }
    }
}

fn main() {
    let mut creds = WifiCredentials::new("MyHome", "");
    println!("{creds:?}  open network? {}", creds.is_open());

    let backup = creds.clone(); //       สำเนาจริง (String ถูกคัดลอก)
    creds.forget();
    println!("after forget: {creds:?}, backup: {backup:?}, same? {}", creds == backup);

    // struct update syntax: สร้างใหม่โดยเอาค่าที่เหลือจากตัวอื่น (เหมือน ..Default::default())
    let other = WifiCredentials { password: "secret123".into(), ..backup.clone() };
    println!("other: {} / {} chars", other.ssid, other.password.len());

    let t = Celsius(31.5);
    println!("temp {} °C", t.0);

    let mut stats = StreamStats::default(); // ทุก field = 0 จาก derive(Default)
    for (len, ok) in [(24_000, true), (23_000, true), (5, false)] {
        stats.add(len, ok);
    }
    println!("{stats:?} avg {} KB", stats.avg_kb());
}
