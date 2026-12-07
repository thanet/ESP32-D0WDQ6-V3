//! ก.10 Closure และ Iterator — cargo run --example a10_closures_iterators

fn main() {
    // ---- closure = ฟังก์ชันไม่มีชื่อ |พารามิเตอร์| ร่างกาย ----
    let double = |x: i32| x * 2;
    println!("double(21) = {}", double(21));

    // closure "จับ" ตัวแปรรอบตัวได้ (ฟังก์ชันธรรมดาทำไม่ได้)
    let val = 5;
    let in_range = |lo: i32, hi: i32| (lo..=hi).contains(&val); // เหมือน camera_control::apply
    println!("{val} in -2..2? {}  in 0..8? {}", in_range(-2, 2), in_range(0, 8));

    // move: ย้ายตัวแปรเข้าไปเป็นของ closure (จำเป็นเมื่อส่งไป thread หรือ handler ของเว็บ)
    let ssid = String::from("MyHome");
    let handler = move || format!("connected to {ssid}");
    // println!("{ssid}");    ❌ ssid ถูกย้ายเข้า closure แล้ว
    println!("{}", handler());

    // closure เป็นพารามิเตอร์ (server.fn_handler("/", Method::Get, |req| { ... }) ก็คือแบบนี้)
    fn on_request(path: &str, handler: impl Fn(&str) -> String) {
        println!("GET {path} -> {}", handler(path));
    }
    on_request("/status", |p| format!("json for {p}"));

    // ---- iterator: ประมวลผลทีละตัวแบบต่อสาย ----
    // ตัวอย่างจริงจาก http_server.rs: หา parameter ใน query
    let query = "var=quality&val=10&debug";
    let val = query
        .split('&') //                    "var=quality", "val=10", "debug"
        .filter_map(|kv| kv.split_once('=')) // ("var","quality"), ("val","10")   (ตัด "debug" ทิ้ง)
        .find(|(k, _)| *k == "val") //    Some(("val","10"))
        .map(|(_, v)| v); //              Some("10")
    println!("val = {val:?}");

    // map / filter / sum / collect
    let frame_sizes = [24_000usize, 23_500, 0, 25_100, 22_900];
    let ok: Vec<usize> = frame_sizes.iter().copied().filter(|&n| n > 0).collect();
    let total: usize = ok.iter().sum();
    let kb: Vec<String> = ok.iter().map(|n| format!("{}KB", n / 1024)).collect();
    println!("ok={} total={} KB list={}", ok.len(), total / 1024, kb.join(","));

    // any / all / position / max
    println!("มีเฟรมเล็กผิดปกติ (<1 KB)? {}", frame_sizes.iter().any(|&n| n < 1024));
    println!("ใหญ่สุด {:?}", frame_sizes.iter().max());

    // enumerate / zip
    let names = ["SDA", "SCL", "XCLK"];
    let pins = [22, 23, 15];
    for (i, (name, pin)) in names.iter().zip(pins).enumerate() {
        println!("{i}: {name} = GPIO{pin}");
    }

    // iterator ขี้เกียจ: ไม่ทำงานจนกว่าจะมีคนดึงค่า (เช่น .collect(), for, .sum())
    let lazy = (1..).map(|n| n * n).take_while(|&n| n < 50);
    println!("squares < 50: {:?}", lazy.collect::<Vec<_>>());
}
