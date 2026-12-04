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
  </style>
</head>
<body>
  <h3>ESP32-CAM (OV5640) Live Stream</h3>
  <img src="/stream" />
</body>
</html>"#;

pub fn start_stream_server() -> Result<EspHttpServer<'static>> {
    let config = HttpConfig {
        stack_size: 8192,
        ..Default::default()
    };

    let mut server = EspHttpServer::new(&config)?;

    server.fn_handler("/", Method::Get, |req| {
        req.into_ok_response()?.write_all(INDEX_HTML.as_bytes())?;
        Ok::<(), anyhow::Error>(())
    })?;

    server.fn_handler("/stream", Method::Get, |req| {
        let headers = [
            ("Content-Type", "multipart/x-mixed-replace; boundary=frame"),
            ("Cache-Control", "no-cache"),
            ("Connection", "close"),
        ];
        let mut resp = req.into_response(200, Some("OK"), &headers)?;

        loop {
            let fb = unsafe { esp_idf_sys::esp_camera_fb_get() };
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

            unsafe { esp_idf_sys::esp_camera_fb_return(fb) };

            if write_result.is_err() {
                info!("ปิดการเชื่อมต่อสตรีม");
                break;
            }
        }

        Ok::<(), anyhow::Error>(())
    })?;

    Ok(server)
}
