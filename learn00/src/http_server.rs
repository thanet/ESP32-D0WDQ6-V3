//! Two HTTP servers (each ESP-IDF server handles one request at a time, and the
//! MJPEG stream never ends — so it gets its own server, otherwise every other page
//! would hang while someone watches the stream):
//!   port 80 — index page + Wi-Fi settings (/wifi)
//!   port 81 — /stream (MJPEG)

use crate::{captive_portal, wifi::SharedWifi, wifi_store::WifiStore};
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
use log::{error, info};

const INDEX_HTML: &str = r#"<!DOCTYPE html>
<html>
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>ESP32-D0WDQ6-V3 OV5640 Stream</title>
  <style>
    body { margin: 0; background: #111; color: #eee; font-family: sans-serif; text-align: center; }
    img { max-width: 96%; height: auto; margin-top: 16px; border: 2px solid #444; }
    a { color: #6af; }
  </style>
</head>
<body>
  <h3>ESP32-CAM (OV5640) Live Stream</h3>
  <img id="stream" />
  <p><a href="/wifi">⚙ ตั้งค่า Wi-Fi</a></p>
  <script>
    // stream is served by the second server on port 81
    document.getElementById('stream').src = 'http://' + location.hostname + ':81/stream';
  </script>
</body>
</html>"#;

/// Port 80: index page + Wi-Fi settings
pub fn start_web_server(wifi: SharedWifi, store: WifiStore) -> Result<EspHttpServer<'static>> {
    let mut server = EspHttpServer::new(&HttpConfig {
        stack_size: 10240,
        max_open_sockets: 3,
        ..Default::default()
    })?;

    server.fn_handler("/", Method::Get, |req| {
        req.into_ok_response()?.write_all(INDEX_HTML.as_bytes())?;
        Ok::<(), anyhow::Error>(())
    })?;
    captive_portal::register_settings(&mut server, wifi, store)?;
    Ok(server)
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

        loop {
            let fb = unsafe { esp_idf_sys::camera::esp_camera_fb_get() };
            if fb.is_null() {
                error!("อ่านเฟรมภาพไม่สำเร็จ");
                FreeRtos::delay_ms(50);
                continue;
            }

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
