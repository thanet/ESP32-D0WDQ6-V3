//! ก.8 Option, Result, ? , if let, let else — cargo run --example a08_option_result

use anyhow::{bail, Context, Result};

/// คืน Option: อาจไม่มีค่า (เหมือนหา query parameter ใน /control)
fn param<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    query.split('&').filter_map(|kv| kv.split_once('=')).find(|(k, _)| *k == name).map(|(_, v)| v)
}

/// คืน Result: อาจล้มเหลว — ? ส่ง error ออกไปทันที
fn parse_val(query: &str) -> Result<i32> {
    let text = param(query, "val").context("ไม่มี val")?; //   Option -> Result ด้วย context
    let val: i32 = text.parse().with_context(|| format!("'{text}' ไม่ใช่ตัวเลข"))?;
    if !(-2..=2).contains(&val) {
        bail!("val={val} ต้องอยู่ระหว่าง -2..2"); //  = return Err(anyhow!(...))
    }
    Ok(val)
}

/// let else: ถ้าไม่ตรง pattern ให้ออกจากฟังก์ชันเลย (เหมือน /reg handler)
fn register_addr(query: &str) -> Result<u16> {
    let Some(text) = param(query, "addr") else {
        bail!("need addr");
    };
    let hex = text.trim_start_matches("0x");
    Ok(u16::from_str_radix(hex, 16)?) //  error ของ std แปลงเป็น anyhow ให้อัตโนมัติด้วย ?
}

fn main() {
    // ---- Option ----
    let q = "var=brightness&val=1";
    println!("var = {:?}, missing = {:?}", param(q, "var"), param(q, "x"));

    // วิธีดึงค่าออกจาก Option
    let var = param(q, "var").unwrap_or("none"); //     ค่าสำรอง
    let len = param(q, "var").map(|v| v.len()); //       แปลงค่าข้างใน ถ้ามี
    println!("var={var} len={len:?}");
    if let Some(v) = param(q, "val") {
        println!("มี val = {v}"); //                     ทำเมื่อมีค่าเท่านั้น
    }
    // then_some: bool -> Option (เหมือน wifi_store::load)
    for ssid in ["MyHome", ""] {
        println!("ssid {ssid:?} -> {:?}", (!ssid.is_empty()).then_some(ssid));
    }

    // ---- Result ----
    for query in ["val=1", "val=9", "val=abc", "x=1"] {
        match parse_val(query) {
            Ok(v) => println!("{query:10} -> Ok({v})"),
            Err(e) => println!("{query:10} -> Err: {e:#}"), // {:#} พิมพ์ทั้ง context และสาเหตุ
        }
    }
    println!("addr: {:?}", register_addr("addr=0x3029").map(|a| format!("0x{a:04X}")));
    println!("addr: {:?}", register_addr("val=1").map_err(|e| e.to_string()));

    // unwrap / expect: "มั่นใจว่าไม่พัง" — ถ้าพังจะ panic (บน ESP32 = รีบูต)
    // ใช้ได้เฉพาะกรณีที่พิสูจน์ได้ว่าไม่มีทางผิด เช่น ค่าคงที่ที่เราเขียนเอง
    let ap_ip: std::net::Ipv4Addr = "192.168.71.1".parse().expect("IP ในโค้ดถูกเสมอ");
    println!("AP IP = {ap_ip}");
}
