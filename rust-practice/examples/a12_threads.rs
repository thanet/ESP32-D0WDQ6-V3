//! ก.12 Thread, Arc<Mutex>, Atomic, Channel — cargo run --example a12_threads

use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

/// static atomic: ตัวแปรกลางที่หลาย thread อ่าน/เขียนได้โดยไม่ต้องล็อก
/// (เหมือน DRIVE และ AF ใน camera_control.rs) — ใช้กับตัวเลขง่ายๆ เท่านั้น
static FRAMES_SENT: AtomicI32 = AtomicI32::new(0);

/// จำลอง Wi-Fi ที่ต้องแชร์ (ของจริง: SharedWifi = Arc<Mutex<BlockingWifi<..>>>)
struct Wifi {
    connected: bool,
    reconnects: u32,
}

fn main() {
    // Arc = นับจำนวนเจ้าของ (clone = เพิ่มเจ้าของ ไม่ใช่สำเนาข้อมูล)
    // Mutex = ใช้ได้ทีละ thread
    let wifi = Arc::new(Mutex::new(Wifi { connected: false, reconnects: 0 }));

    // thread ตรวจ Wi-Fi (เหมือน wifi::spawn_reconnect_monitor)
    let monitor = {
        let wifi = wifi.clone(); //        สำเนา "ตัวชี้" สำหรับ thread นี้
        thread::Builder::new()
            .name("wifi-monitor".into())
            .stack_size(16 * 1024) //      บน ESP32 ต้องกำหนดเองเสมอ (RAM น้อย)
            .spawn(move || {
                for _ in 0..3 {
                    {
                        let mut w = wifi.lock().unwrap(); // ล็อก
                        if !w.connected {
                            w.connected = true;
                            w.reconnects += 1;
                            println!("[monitor] ต่อใหม่แล้ว");
                        }
                    } //                    ล็อกถูกปล่อยตรงนี้ (w หมด scope) — อย่าถือล็อกตอน sleep!
                    thread::sleep(Duration::from_millis(30));
                }
            })
            .unwrap()
    };

    // thread หลักทำ Wi-Fi หลุด
    thread::sleep(Duration::from_millis(10));
    wifi.lock().unwrap().connected = false;
    println!("[main] Wi-Fi หลุด!");

    // channel: thread หนึ่งส่งข้อมูลให้อีก thread (รูปแบบ IoT: thread อ่านเซนเซอร์ → thread ส่งข้อมูล)
    let (tx, rx) = mpsc::channel::<f32>();
    let sensor = thread::spawn(move || {
        for i in 0..3 {
            tx.send(30.0 + i as f32).unwrap();
            FRAMES_SENT.fetch_add(1, Ordering::Relaxed);
            thread::sleep(Duration::from_millis(5));
        }
        // tx ถูกทำลายตรงนี้ → rx รู้ว่าจบ
    });
    for reading in rx {
        println!("[main] ได้ค่า {reading} °C");
    }

    monitor.join().unwrap(); //           รอ thread จบ
    sensor.join().unwrap();
    let w = wifi.lock().unwrap();
    println!("connected={} reconnects={} sent={}", w.connected, w.reconnects, FRAMES_SENT.load(Ordering::Relaxed));
    println!("Arc ถูกถือโดย {} เจ้าของ", Arc::strong_count(&wifi));
}
