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
use log::info;
use std::time::{Duration, Instant};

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

    // Live tuning for debugging image corruption, e.g.
    //   /tune?tx=34        Wi-Fi max TX power in 0.25 dBm units (34 = 8.5 dBm, 80 = 20 dBm)
    //   /tune?drive=3      OV5640 output drive strength 0..3 (1x, 2x, 3x, 4x)
    //   /tune?quality=12   JPEG quality (lower number = better quality, bigger frames)
    // With no parameters it just reports the current TX power.
    server.fn_handler("/tune", Method::Get, |req| {
        let uri = req.uri().to_owned();
        let query = uri.split_once('?').map(|(_, q)| q).unwrap_or("");
        let mut report = String::new();
        unsafe {
            let sensor = esp_idf_sys::camera::esp_camera_sensor_get();
            for (key, value) in query.split('&').filter_map(|kv| kv.split_once('=')) {
                let Ok(v) = value.parse::<i32>() else { continue };
                match key {
                    "tx" => {
                        let rc = esp_idf_sys::esp_wifi_set_max_tx_power(v as i8);
                        report += &format!("tx={v} rc={rc}\n");
                    }
                    "drive" if !sensor.is_null() => {
                        // 0x302C bits[7:6] = pad output drive capability
                        let rc = (*sensor).set_reg.map_or(-1, |f| f(sensor, 0x302C, 0xC0, (v & 3) << 6));
                        report += &format!("drive={v} rc={rc}\n");
                    }
                    "quality" if !sensor.is_null() => {
                        let rc = (*sensor).set_quality.map_or(-1, |f| f(sensor, v));
                        report += &format!("quality={v} rc={rc}\n");
                    }
                    _ => report += &format!("ignored {key}\n"),
                }
            }
            let mut tx: i8 = 0;
            esp_idf_sys::esp_wifi_get_max_tx_power(&mut tx);
            report += &format!("current tx={tx} ({:.1} dBm)\n", tx as f32 / 4.0);
        }
        info!("tune: {}", report.replace('\n', "; "));
        req.into_ok_response()?.write_all(report.as_bytes())?;
        Ok::<(), anyhow::Error>(())
    })?;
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
        info!("เริ่มสตรีม");

        // statistics, printed every 5 s
        let mut window = Instant::now();
        let (mut frames, mut bytes, mut failed) = (0u32, 0usize, 0u32);

        loop {
            if window.elapsed() >= Duration::from_secs(5) {
                let secs = window.elapsed().as_secs_f32();
                info!(
                    "สตรีม: {:.1} fps, เฉลี่ย {} KB/เฟรม, อ่านเฟรมพลาด {} ครั้ง",
                    frames as f32 / secs,
                    if frames > 0 { bytes / frames as usize / 1024 } else { 0 },
                    failed
                );
                window = Instant::now();
                (frames, bytes, failed) = (0, 0, 0);
            }

            let fb = unsafe { esp_idf_sys::camera::esp_camera_fb_get() };
            if fb.is_null() {
                failed += 1;
                FreeRtos::delay_ms(50);
                continue;
            }
            frames += 1;
            bytes += unsafe { (*fb).len };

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
