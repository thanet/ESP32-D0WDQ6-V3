//! Wi-Fi setup over the web.
//!
//! * `register_settings()` adds the settings page (/wifi) to any HTTP server —
//!   used both in normal mode and in portal mode.
//! * `run()` starts setup mode: an open hotspot + DNS server that answers every
//!   name with our own IP, so phones/laptops pop up the setup page automatically.

use crate::wifi::SharedWifi;
use crate::wifi_store::{WifiCredentials, WifiStore};
use anyhow::Result;
use esp_idf_svc::{
    http::{
        server::{Configuration as HttpConfig, EspHttpConnection, EspHttpServer, Request},
        Method,
    },
    io::Write,
    ipv4,
    netif::{EspNetif, NetifConfiguration},
    wifi::{AccessPointConfiguration, AuthMethod, ClientConfiguration, Configuration},
};
use log::{info, warn};
use std::{
    net::{Ipv4Addr, UdpSocket},
    thread,
    time::{Duration, Instant},
};

pub const AP_SSID: &str = "ESP32-CAM-Setup";
const AP_IP: Ipv4Addr = Ipv4Addr::new(192, 168, 71, 1);

// ------------------------------------------------------------------ setup mode

/// Start setup mode and serve the portal. Never returns (the device reboots after
/// new settings are saved). If `timeout` is set, reboot after it to retry the saved network.
pub fn run(wifi: SharedWifi, store: WifiStore, timeout: Option<Duration>) -> Result<()> {
    let ip = {
        let mut w = wifi.lock().unwrap();
        let _ = w.stop();

        // The default hotspot tells phones to use 8.8.8.8 as DNS, so our DNS server
        // never sees their lookups and no popup appears. Hand out our own IP instead.
        let ap_netif = EspNetif::new_with_conf(&NetifConfiguration {
            // must differ from the default AP netif ("WIFI_AP_DEF"), which still exists
            key: "WIFI_AP_PORTAL".try_into().unwrap(),
            ip_configuration: Some(ipv4::Configuration::Router(ipv4::RouterConfiguration {
                dns: Some(AP_IP),
                secondary_dns: None,
                ..Default::default()
            })),
            ..NetifConfiguration::wifi_default_router()
        })?;
        w.wifi_mut().swap_netif_ap(ap_netif)?;

        // Mixed = hotspot + station, so the setup page can still scan for networks
        w.set_configuration(&Configuration::Mixed(
            ClientConfiguration::default(),
            AccessPointConfiguration {
                ssid: AP_SSID.try_into().unwrap(),
                auth_method: AuthMethod::None,
                channel: 1,
                max_connections: 4,
                ..Default::default()
            },
        ))?;
        w.start()?;
        w.wifi().ap_netif().get_ip_info()?.ip
    };
    info!("==== โหมดตั้งค่า Wi-Fi ====");
    info!("เชื่อมต่อ Wi-Fi ชื่อ '{AP_SSID}' (ไม่มีรหัส) แล้วเปิด http://{ip}/");

    thread::Builder::new()
        .name("dns".into())
        .stack_size(4096)
        .spawn(move || {
            if let Err(e) = dns_server(ip) {
                warn!("DNS server หยุดทำงาน: {e}");
            }
        })?;

    let mut server = EspHttpServer::new(&HttpConfig {
        uri_match_wildcard: true,
        stack_size: 10240,
        ..Default::default()
    })?;
    register_settings(&mut server, wifi, store)?;

    // Everything else (incl. OS "is there internet?" checks such as /generate_204,
    // /hotspot-detect.html, /connecttest.txt) is redirected to the settings page,
    // which makes the phone/laptop show the "sign in to network" popup.
    let target = format!("http://{ip}/wifi");
    server.fn_handler("/*", Method::Get, move |req| {
        info!("portal: {} -> redirect", req.uri());
        req.into_response(302, Some("Found"), &[("Location", target.as_str())])?;
        Ok::<(), anyhow::Error>(())
    })?;

    let started = Instant::now();
    loop {
        thread::sleep(Duration::from_secs(1));
        if timeout.is_some_and(|t| started.elapsed() > t) {
            info!("หมดเวลาโหมดตั้งค่า — รีบูตเพื่อลองเชื่อมต่อเครือข่ายเดิมอีกครั้ง");
            crate::camera::restart();
        }
    }
}

/// Minimal DNS server: answers every A query with `ip`.
fn dns_server(ip: Ipv4Addr) -> Result<()> {
    let socket = UdpSocket::bind("0.0.0.0:53")?;
    let mut buf = [0u8; 512];
    loop {
        let (len, src) = socket.recv_from(&mut buf)?;
        if len < 12 {
            continue;
        }
        // Find the end of the (first) question: QNAME labels, then QTYPE(2) + QCLASS(2)
        let mut i = 12;
        while i < len && buf[i] != 0 {
            i += buf[i] as usize + 1;
        }
        let qend = i + 5;
        if qend > len {
            continue;
        }
        let is_a_query = buf[i + 1] == 0 && buf[i + 2] == 1;

        let mut resp = Vec::with_capacity(qend + 16);
        resp.extend_from_slice(&buf[..qend]); // header + question
        resp[2] = 0x81; // QR=1 (response), RD copied
        resp[3] = 0x80; // RA=1, no error
        resp[4..6].copy_from_slice(&[0, 1]); // QDCOUNT = 1
        resp[6..8].copy_from_slice(&[0, is_a_query as u8]); // ANCOUNT
        resp[8..12].fill(0); // NSCOUNT, ARCOUNT
        if is_a_query {
            resp.extend_from_slice(&[0xC0, 0x0C]); // name = pointer to question
            resp.extend_from_slice(&[0, 1, 0, 1]); // TYPE A, CLASS IN
            resp.extend_from_slice(&60u32.to_be_bytes()); // TTL 60 s
            resp.extend_from_slice(&[0, 4]);
            resp.extend_from_slice(&ip.octets());
        }
        let _ = socket.send_to(&resp, src);
    }
}

// ------------------------------------------------------------------ settings page

/// Adds GET /wifi, POST /wifi/save, POST /wifi/forget to `server`.
pub fn register_settings(server: &mut EspHttpServer<'static>, wifi: SharedWifi, store: WifiStore) -> Result<()> {
    {
        let wifi = wifi.clone();
        let store = store.clone();
        server.fn_handler("/wifi", Method::Get, move |req| {
            let page = settings_page(&wifi, &store);
            req.into_response(200, Some("OK"), &[("Content-Type", "text/html; charset=utf-8")])?
                .write_all(page.as_bytes())?;
            Ok::<(), anyhow::Error>(())
        })?;
    }
    {
        let store = store.clone();
        server.fn_handler("/wifi/save", Method::Post, move |mut req| {
            let body = read_body(&mut req)?;
            let ssid = form_value(&body, "ssid").unwrap_or_default().trim().to_owned();
            let password = form_value(&body, "password").unwrap_or_default();

            let error = if ssid.is_empty() || ssid.len() > 32 {
                Some("ชื่อ Wi-Fi (SSID) ต้องมี 1-32 ตัวอักษร")
            } else if !password.is_empty() && !(8..=63).contains(&password.len()) {
                Some("รหัสผ่านต้องว่าง (เครือข่ายเปิด) หรือยาว 8-63 ตัวอักษร")
            } else {
                None
            };
            if let Some(msg) = error {
                return message_page(req, "ข้อมูลไม่ถูกต้อง", msg, false);
            }

            store.save(&WifiCredentials { ssid: ssid.clone(), password })?;
            info!("บันทึก Wi-Fi ใหม่: '{ssid}' — กำลังรีบูต");
            let msg = format!("บันทึกแล้ว อุปกรณ์จะรีบูตและเชื่อมต่อ '{}' — หากเชื่อมต่อไม่ได้ จะกลับมาเปิด '{AP_SSID}' อีกครั้ง", html_escape(&ssid));
            message_page(req, "บันทึกสำเร็จ", &msg, true)
        })?;
    }
    server.fn_handler("/wifi/forget", Method::Post, move |req| {
        store.forget()?;
        info!("ลบการตั้งค่า Wi-Fi แล้ว — กำลังรีบูตเข้าโหมดตั้งค่า");
        let msg = format!("ลบการตั้งค่าแล้ว อุปกรณ์จะรีบูตและเปิด Wi-Fi '{AP_SSID}' ให้ตั้งค่าใหม่");
        message_page(req, "ลบการตั้งค่าแล้ว", &msg, true)
    })?;
    Ok(())
}

fn settings_page(wifi: &SharedWifi, store: &WifiStore) -> String {
    let saved = store.load().ok().flatten().map(|c| c.ssid);

    // Scan nearby networks (takes ~2 s)
    let (connected, networks) = {
        let mut w = wifi.lock().unwrap();
        let connected = w.is_connected().unwrap_or(false);
        let mut list = w.scan().unwrap_or_default();
        list.sort_by_key(|ap| std::cmp::Reverse(ap.signal_strength));
        list.dedup_by(|a, b| a.ssid == b.ssid);
        (connected, list)
    };

    let mut rows = String::new();
    for ap in networks.iter().filter(|ap| !ap.ssid.is_empty()) {
        let name = html_escape(&ap.ssid);
        let lock = if ap.auth_method == Some(AuthMethod::None) { "" } else { "🔒" };
        rows.push_str(&format!(
            "<li onclick=\"pick(this)\" data-ssid=\"{name}\"><span>{name}</span><small>{lock} {} dBm</small></li>",
            ap.signal_strength
        ));
    }
    if rows.is_empty() {
        rows.push_str("<li><span>ไม่พบเครือข่าย — กดรีเฟรช</span></li>");
    }

    let status = match (&saved, connected) {
        (Some(s), true) => format!("เชื่อมต่ออยู่กับ <b>{}</b>", html_escape(s)),
        (Some(s), false) => format!("บันทึกไว้: <b>{}</b> (ยังไม่ได้เชื่อมต่อ)", html_escape(s)),
        (None, _) => "ยังไม่ได้ตั้งค่า Wi-Fi".to_owned(),
    };

    format!(
        r#"<!DOCTYPE html><html><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>ตั้งค่า Wi-Fi</title><style>{CSS}</style></head><body><main>
<h2>ตั้งค่า Wi-Fi</h2>
<p class="status">{status}</p>
<h3>เครือข่ายที่พบ <a href="/wifi">รีเฟรช</a></h3>
<ul>{rows}</ul>
<form method="post" action="/wifi/save">
  <label>ชื่อ Wi-Fi (SSID)<input id="ssid" name="ssid" maxlength="32" required></label>
  <label>รหัสผ่าน<input id="pw" name="password" type="password" maxlength="63"></label>
  <label class="row"><input type="checkbox" onclick="pw.type=this.checked?'text':'password'"> แสดงรหัสผ่าน</label>
  <button>บันทึกและเชื่อมต่อ</button>
</form>
<form method="post" action="/wifi/forget" onsubmit="return confirm('ลบการตั้งค่า Wi-Fi?')">
  <button class="secondary">ลบการตั้งค่า Wi-Fi</button>
</form>
<p><a href="/">← กลับหน้ากล้อง</a></p>
</main><script>
function pick(li){{ssid.value=li.dataset.ssid;pw.focus();}}
</script></body></html>"#
    )
}

const CSS: &str = "body{margin:0;background:#111;color:#eee;font-family:sans-serif}\
main{max-width:420px;margin:auto;padding:16px}h3 a{font-size:.8em;float:right}\
a{color:#6af}.status{background:#222;padding:10px;border-radius:6px}\
ul{list-style:none;padding:0;max-height:260px;overflow:auto;border:1px solid #333;border-radius:6px}\
li{display:flex;justify-content:space-between;padding:10px;border-bottom:1px solid #222;cursor:pointer}\
li:hover{background:#1d2a3a}small{color:#999}label{display:block;margin:12px 0}\
input:not([type=checkbox]){display:block;width:100%;box-sizing:border-box;padding:10px;margin-top:4px;\
background:#222;color:#eee;border:1px solid #444;border-radius:6px;font-size:16px}\
button{width:100%;padding:12px;margin-top:8px;border:0;border-radius:6px;background:#2a7;color:#fff;font-size:16px}\
button.secondary{background:#533}";

fn message_page(req: Request<&mut EspHttpConnection>, title: &str, msg: &str, reboot: bool) -> Result<()> {
    let back = if reboot { "" } else { "<p><a href=\"/wifi\">← กลับ</a></p>" };
    let page = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
<title>{title}</title><style>{CSS}</style></head><body><main><h2>{title}</h2><p>{msg}</p>{back}</main></body></html>"
    );
    req.into_response(200, Some("OK"), &[("Content-Type", "text/html; charset=utf-8")])?
        .write_all(page.as_bytes())?;
    if reboot {
        // reboot shortly after, so the response reaches the browser first
        thread::spawn(|| {
            thread::sleep(Duration::from_millis(1500));
            crate::camera::restart();
        });
    }
    Ok(())
}

// ------------------------------------------------------------------ small helpers

fn read_body(req: &mut Request<&mut EspHttpConnection>) -> Result<String> {
    let mut buf = vec![0u8; 1024];
    let mut len = 0;
    while len < buf.len() {
        let n = req.read(&mut buf[len..])?;
        if n == 0 {
            break;
        }
        len += n;
    }
    Ok(String::from_utf8_lossy(&buf[..len]).into_owned())
}

/// Get one field from an `application/x-www-form-urlencoded` body
fn form_value(body: &str, key: &str) -> Option<String> {
    body.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (url_decode(k) == key).then(|| url_decode(v))
    })
}

fn url_decode(s: &str) -> String {
    fn hex(c: u8) -> Option<u8> {
        (c as char).to_digit(16).map(|d| d as u8)
    }
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => match (hex(b[i + 1]), hex(b[i + 2])) {
                (Some(h), Some(l)) => {
                    out.push(h << 4 | l);
                    i += 2;
                }
                _ => out.push(b'%'),
            },
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
