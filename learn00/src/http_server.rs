//! Two HTTP servers (each ESP-IDF server handles one request at a time, and the
//! MJPEG stream never ends — so it gets its own server, otherwise every other page
//! would hang while someone watches the stream):
//!   port 80 — control page, camera settings, still photo, Wi-Fi settings (/wifi)
//!   port 81 — /stream (MJPEG)

use crate::{
    camera_control::{self, CameraSettings},
    captive_portal,
    wifi::SharedWifi,
    wifi_store::WifiStore,
};
use anyhow::Result;
use esp_idf_svc::{
    hal::delay::FreeRtos,
    http::{
        server::{Configuration as HttpConfig, EspHttpServer},
        Method,
    },
    io::Write,
    sys as esp_idf_sys,
};
use log::{info, warn};
use std::time::{Duration, Instant};

/// The web page lives in its own file so it can be edited as normal HTML;
/// `include_str!` copies it into the firmware at compile time.
const INDEX_HTML: &str = include_str!("index.html");

/// Port 80: control page, camera settings API, still photo, Wi-Fi settings
///
///   GET /                       the page (src/index.html)
///   GET /status                 all camera settings as JSON
///   GET /control?var=X&val=N    change one setting (saved in flash)
///   GET /control?var=reset      forget saved settings and reboot
///   GET /capture                one JPEG photo
pub fn start_web_server(
    wifi: SharedWifi,
    store: WifiStore,
    cam: CameraSettings,
) -> Result<EspHttpServer<'static>> {
    let mut server = EspHttpServer::new(&HttpConfig {
        stack_size: 10240,
        max_open_sockets: 4,
        ..Default::default()
    })?;

    server.fn_handler("/", Method::Get, |req| {
        req.into_response(200, Some("OK"), &[("Content-Type", "text/html; charset=utf-8")])?
            .write_all(INDEX_HTML.as_bytes())?;
        Ok::<(), anyhow::Error>(())
    })?;

    server.fn_handler("/status", Method::Get, |req| {
        let json = camera_control::status_json();
        req.into_response(200, Some("OK"), &[("Content-Type", "application/json"), ("Cache-Control", "no-cache")])?
            .write_all(json.as_bytes())?;
        Ok::<(), anyhow::Error>(())
    })?;

    server.fn_handler("/control", Method::Get, move |req| {
        let uri = req.uri().to_owned();
        let query = uri.split_once('?').map(|(_, q)| q).unwrap_or("");
        let param = |name: &str| {
            query.split('&').filter_map(|kv| kv.split_once('=')).find(|(k, _)| *k == name).map(|(_, v)| v)
        };
        let var = param("var").unwrap_or("");
        let val = param("val").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);

        if var == "reset" {
            info!("ล้างการตั้งค่ากล้อง แล้วรีบูต");
            cam.reset()?;
            req.into_ok_response()?.write_all(b"OK, rebooting")?;
            FreeRtos::delay_ms(500);
            crate::camera::restart();
        }
        match cam.set(var, val) {
            Ok(()) => {
                info!("กล้อง: {var} = {val}");
                req.into_ok_response()?.write_all(b"OK")?;
            }
            Err(e) => {
                warn!("กล้อง: {e}");
                req.into_status_response(400)?.write_all(e.to_string().as_bytes())?;
            }
        }
        Ok::<(), anyhow::Error>(())
    })?;

    server.fn_handler("/capture", Method::Get, |req| {
        // try a few frames in case one is corrupt
        for _ in 0..4 {
            let fb = unsafe { esp_idf_sys::camera::esp_camera_fb_get() };
            if fb.is_null() {
                continue;
            }
            let frame = unsafe { std::slice::from_raw_parts((*fb).buf, (*fb).len) };
            if jpeg_ok(frame) {
                let result = req
                    .into_response(200, Some("OK"), &[
                        ("Content-Type", "image/jpeg"),
                        ("Content-Disposition", "inline; filename=capture.jpg"),
                        ("Cache-Control", "no-cache"),
                    ])
                    .and_then(|mut resp| resp.write_all(frame));
                unsafe { esp_idf_sys::camera::esp_camera_fb_return(fb) };
                result?;
                return Ok(());
            }
            unsafe { esp_idf_sys::camera::esp_camera_fb_return(fb) };
        }
        req.into_status_response(503)?.write_all(b"capture failed")?;
        Ok::<(), anyhow::Error>(())
    })?;

    // Sensor register access for experiments:
    //   /reg?addr=0x3029             read
    //   /reg?addr=0x3022&val=0x03    write, then read back
    server.fn_handler("/reg", Method::Get, |req| {
        let uri = req.uri().to_owned();
        let query = uri.split_once('?').map(|(_, q)| q).unwrap_or("");
        let num = |name: &str| {
            query.split('&').filter_map(|kv| kv.split_once('=')).find(|(k, _)| *k == name).and_then(|(_, v)| {
                match v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
                    Some(hex) => i32::from_str_radix(hex, 16).ok(),
                    None => v.parse().ok(),
                }
            })
        };
        let Some(addr) = num("addr") else {
            req.into_status_response(400)?.write_all(b"need addr")?;
            return Ok(());
        };
        let text = match camera_control::reg(addr, num("val")) {
            Ok(v) => format!("0x{addr:04X} = 0x{v:02X} ({v})\n"),
            Err(e) => format!("error: {e}\n"),
        };
        info!("reg: {}", text.trim());
        req.into_ok_response()?.write_all(text.as_bytes())?;
        Ok::<(), anyhow::Error>(())
    })?;

    captive_portal::register_settings(&mut server, wifi, store)?;
    Ok(server)
}

/// Check that a frame is a complete, decodable-looking JPEG.
///
/// A flipped bit on the camera data wires usually shows up as an invalid marker
/// (0xFF followed by a byte that isn't allowed there) inside the compressed data.
/// Browsers often stop showing an MJPEG stream after one such frame — the screen
/// goes dark — so we drop bad frames instead of sending them.
fn jpeg_ok(b: &[u8]) -> bool {
    // must start with SOI (FF D8)
    if b.len() < 4 || b[0] != 0xFF || b[1] != 0xD8 {
        return false;
    }
    // walk the header segments (FF xx + 2-byte length) until SOS (FF DA)
    let mut i = 2;
    let data_start = loop {
        if i + 4 > b.len() || b[i] != 0xFF {
            return false;
        }
        let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        if b[i + 1] == 0xDA {
            break i + 2 + len;
        }
        i += 2 + len;
    };
    // compressed data: only FF 00, FF D0..D7 (restart) or fill bytes FF FF are allowed,
    // and it must end with EOI (FF D9)
    let mut i = data_start;
    while i + 1 < b.len() {
        if b[i] == 0xFF {
            match b[i + 1] {
                0x00 | 0xD0..=0xD7 => i += 2,
                0xFF => i += 1,
                0xD9 => return true,
                _ => return false,
            }
        } else {
            i += 1;
        }
    }
    false // no EOI = truncated frame
}

/// Port 81: MJPEG stream
pub fn start_stream_server() -> Result<EspHttpServer<'static>> {
    let mut server = EspHttpServer::new(&HttpConfig {
        http_port: 81,
        ctrl_port: 32769, // must differ from the port-80 server's control port
        stack_size: 8192,
        max_open_sockets: 2,
        ..Default::default()
    })?;

    server.fn_handler("/stream", Method::Get, |req| {
        let headers = [
            ("Content-Type", "multipart/x-mixed-replace; boundary=frame"),
            ("Cache-Control", "no-cache"),
            ("Access-Control-Allow-Origin", "*"),
            ("Connection", "close"),
        ];
        let mut resp = req.into_response(200, Some("OK"), &headers)?;
        info!("เริ่มสตรีม");

        // statistics, printed every 5 s
        let mut window = Instant::now();
        let (mut frames, mut bytes, mut failed, mut corrupt) = (0u32, 0usize, 0u32, 0u32);

        loop {
            if window.elapsed() >= Duration::from_secs(5) {
                let secs = window.elapsed().as_secs_f32();
                info!(
                    "สตรีม: {:.1} fps, เฉลี่ย {} KB/เฟรม, อ่านเฟรมพลาด {} ครั้ง, ภาพเสีย(ทิ้ง) {} ภาพ",
                    frames as f32 / secs,
                    if frames > 0 { bytes / frames as usize / 1024 } else { 0 },
                    failed,
                    corrupt
                );
                window = Instant::now();
                (frames, bytes, failed, corrupt) = (0, 0, 0, 0);
            }

            let fb = unsafe { esp_idf_sys::camera::esp_camera_fb_get() };
            if fb.is_null() {
                failed += 1;
                FreeRtos::delay_ms(50);
                continue;
            }
            let frame = unsafe { std::slice::from_raw_parts((*fb).buf, (*fb).len) };
            if !jpeg_ok(frame) {
                corrupt += 1;
                unsafe { esp_idf_sys::camera::esp_camera_fb_return(fb) };
                continue;
            }
            frames += 1;
            bytes += frame.len();

            let write_result = unsafe {
                let len = (*fb).len;
                let buf = std::slice::from_raw_parts((*fb).buf, len);
                let part_header = format!(
                    "--frame\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\n\r\n",
                    len
                );

                resp.write_all(part_header.as_bytes())
                    .and_then(|_| resp.write_all(buf))
                    .and_then(|_| resp.write_all(b"\r\n"))
            };

            unsafe { esp_idf_sys::camera::esp_camera_fb_return(fb) };

            if write_result.is_err() {
                info!("ปิดการเชื่อมต่อสตรีม");
                break;
            }
        }

        Ok::<(), anyhow::Error>(())
    })?;

    Ok(server)
}
