//! ก.7 enum — ค่าที่เป็นได้ "อย่างใดอย่างหนึ่ง" — cargo run --example a07_enum

/// สถานะ Wi-Fi ของบอร์ด แต่ละแบบเก็บข้อมูลต่างกันได้
#[derive(Debug, Clone, PartialEq)]
enum WifiState {
    Connecting { attempt: u32 },
    Connected([u8; 4]), //  IP address
    SetupMode,
}

impl WifiState {
    /// state machine: สถานะถัดไปขึ้นกับสถานะปัจจุบันและเหตุการณ์
    fn next(self, got_ip: Option<[u8; 4]>) -> WifiState {
        match (self, got_ip) {
            (WifiState::Connecting { .. }, Some(ip)) => WifiState::Connected(ip),
            (WifiState::Connecting { attempt }, None) if attempt < 5 => WifiState::Connecting { attempt: attempt + 1 },
            (WifiState::Connecting { .. }, None) => WifiState::SetupMode,
            (state, _) => state, // สถานะอื่นไม่เปลี่ยน
        }
    }

    fn led_pattern(&self) -> &'static str {
        match self {
            WifiState::Connecting { .. } => "กระพริบเร็ว",
            WifiState::Connected(_) => "ติดค้าง",
            WifiState::SetupMode => "กระพริบช้า",
        }
    }
}

/// enum แบบไม่มีข้อมูล + กำหนดตัวเลขได้ (เหมือน framesize_t ของไดรเวอร์กล้อง)
#[derive(Debug, Clone, Copy)]
#[repr(u32)]
enum FrameSize {
    Vga = 10,
    Svga = 11,
    Hd = 13,
}

fn main() {
    let mut state = WifiState::Connecting { attempt: 1 };
    let events = [None, None, Some([192, 168, 1, 49])];
    for ev in events {
        state = state.next(ev);
        println!("{state:?} → LED {}", state.led_pattern());
    }
    if let WifiState::Connected(ip) = &state {
        println!("เปิดเบราว์เซอร์ไปที่ http://{}.{}.{}.{}/", ip[0], ip[1], ip[2], ip[3]);
    }

    for fs in [FrameSize::Vga, FrameSize::Svga, FrameSize::Hd] {
        println!("{fs:?} = {}", fs as u32);
    }

    // Option และ Result ก็เป็นแค่ enum ธรรมดาในไลบรารีมาตรฐาน:
    //   enum Option<T>    { Some(T), None }
    //   enum Result<T, E> { Ok(T), Err(E) }
    let maybe: Option<u8> = None;
    println!("Option ก็คือ enum: {maybe:?}");
}
