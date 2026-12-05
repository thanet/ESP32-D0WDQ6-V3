//! Camera pin mapper — diagnostic #2 (run after pin_finder)
//!
//! Run:  cargo run --bin cam_mapper
//!
//! Starts from the pins pin_finder confirmed (XCLK=15, SDA=22, SCL=23) and finds the rest:
//!   Step A: power pin  — hold candidates HIGH, drop one LOW at a time; the one that
//!                        makes the sensor stop answering keeps it powered
//!   Step B: sync pins  — make the sensor stream with a solid BLACK test pattern, so data
//!                        lines stay still and only PCLK (fastest), HREF, VSYNC (slowest) toggle;
//!                        then show color bars / live image: the new toggling pins = D0..D7
//!   Step C: data order — capture a grayscale frame with the real driver, rank the bits by how
//!                        often they change between neighbour pixels (LSB changes most), then
//!                        confirm by capturing a real JPEG (must start with FF D8)

use core::ptr::read_volatile;
use esp_idf_svc::{
    hal::delay::FreeRtos,
    log::EspLogger,
    sys::{self as esp, camera},
};
use log::{info, warn};

const XCLK: i32 = 15;
const SDA: i32 = 22;
const SCL: i32 = 23;
const OV5640_ADDR: u8 = 0x3C;
const PORT: esp::i2c_port_t = esp::i2c_port_t_I2C_NUM_1;

/// Output-capable pins that could be the power/reset line
const OUT_CANDIDATES: [i32; 15] = [0, 2, 4, 5, 12, 13, 14, 18, 19, 21, 25, 26, 27, 32, 33];
/// Input-only pins (could be data/sync lines, never power)
const INPUT_ONLY: [i32; 4] = [34, 35, 36, 39];

// ESP32 GPIO input registers: GPIO_IN_REG = GPIO0..31, GPIO_IN1_REG bits 0..7 = GPIO32..39
const GPIO_IN_REG: *const u32 = 0x3FF4_403C as *const u32;
const GPIO_IN1_REG: *const u32 = 0x3FF4_4040 as *const u32;

fn main() {
    esp::link_patches();
    EspLogger::initialize_default();
    unsafe {
        for tag in [c"ledc", c"gpio", c"i2c", c"i2c.master"] {
            esp::esp_log_level_set(tag.as_ptr(), esp::esp_log_level_t_ESP_LOG_ERROR);
        }
    }
    info!("===== Camera pin mapper =====");
    FreeRtos::delay_ms(500);

    let Some(power) = step_a_power() else {
        return idle();
    };
    let Some((vsync, href, pclk, data)) = step_b_sync(&power) else {
        return idle();
    };
    step_c_data_order(&power, vsync, href, pclk, &data);
    idle();
}

fn idle() {
    info!("Done. Press CTRL+C to exit the monitor.");
    loop {
        FreeRtos::delay_ms(10_000);
    }
}

// ---------------------------------------------------------------- helpers

fn park(pin: i32, level: u32) {
    unsafe {
        esp::gpio_reset_pin(pin);
        esp::gpio_set_direction(pin, esp::gpio_mode_t_GPIO_MODE_OUTPUT);
        esp::gpio_set_level(pin, level);
    }
}

fn make_input(pin: i32) {
    unsafe {
        esp::gpio_reset_pin(pin);
        esp::gpio_set_direction(pin, esp::gpio_mode_t_GPIO_MODE_INPUT);
        // pull-down so unconnected pins read a steady 0 (34-39 have no internal pulls; ignored)
        esp::gpio_set_pull_mode(pin, esp::gpio_pull_mode_t_GPIO_PULLDOWN_ONLY);
    }
}

fn start_xclk(hz: u32) {
    unsafe {
        let timer = esp::ledc_timer_config_t {
            speed_mode: esp::ledc_mode_t_LEDC_LOW_SPEED_MODE,
            duty_resolution: esp::ledc_timer_bit_t_LEDC_TIMER_1_BIT,
            timer_num: esp::ledc_timer_t_LEDC_TIMER_0,
            freq_hz: hz,
            clk_cfg: esp::soc_periph_ledc_clk_src_legacy_t_LEDC_AUTO_CLK,
            deconfigure: false,
        };
        esp::ledc_timer_config(&timer);
        let ch = esp::ledc_channel_config_t {
            gpio_num: XCLK,
            speed_mode: esp::ledc_mode_t_LEDC_LOW_SPEED_MODE,
            channel: esp::ledc_channel_t_LEDC_CHANNEL_0,
            intr_type: esp::ledc_intr_type_t_LEDC_INTR_DISABLE,
            timer_sel: esp::ledc_timer_t_LEDC_TIMER_0,
            duty: 1,
            hpoint: 0,
            ..Default::default()
        };
        esp::ledc_channel_config(&ch);
    }
}

fn stop_xclk() {
    unsafe {
        esp::ledc_stop(esp::ledc_mode_t_LEDC_LOW_SPEED_MODE, esp::ledc_channel_t_LEDC_CHANNEL_0, 0);
    }
    park(XCLK, 0);
}

fn i2c_install() {
    unsafe {
        let mut conf = esp::i2c_config_t {
            mode: esp::i2c_mode_t_I2C_MODE_MASTER,
            sda_io_num: SDA,
            scl_io_num: SCL,
            sda_pullup_en: true,
            scl_pullup_en: true,
            ..Default::default()
        };
        conf.__bindgen_anon_1.master.clk_speed = 100_000;
        esp::i2c_param_config(PORT, &conf);
        esp::i2c_driver_install(PORT, conf.mode, 0, 0, 0);
    }
}

fn i2c_uninstall() {
    unsafe {
        esp::i2c_driver_delete(PORT);
    }
}

fn probe() -> bool {
    unsafe {
        let cmd = esp::i2c_cmd_link_create();
        esp::i2c_master_start(cmd);
        esp::i2c_master_write_byte(cmd, OV5640_ADDR << 1, true);
        esp::i2c_master_stop(cmd);
        let rc = esp::i2c_master_cmd_begin(PORT, cmd, 2);
        esp::i2c_cmd_link_delete(cmd);
        rc == esp::ESP_OK
    }
}

/// Write one OV5640 register (16-bit address)
fn wr(reg: u16, val: u8) -> bool {
    unsafe {
        let cmd = esp::i2c_cmd_link_create();
        esp::i2c_master_start(cmd);
        esp::i2c_master_write_byte(cmd, OV5640_ADDR << 1, true);
        esp::i2c_master_write_byte(cmd, (reg >> 8) as u8, true);
        esp::i2c_master_write_byte(cmd, reg as u8, true);
        esp::i2c_master_write_byte(cmd, val, true);
        esp::i2c_master_stop(cmd);
        let rc = esp::i2c_master_cmd_begin(PORT, cmd, 5);
        esp::i2c_cmd_link_delete(cmd);
        rc == esp::ESP_OK
    }
}

/// Sample all GPIO input levels as fast as possible for `ms` and count level changes per pin
fn sample(ms: i64) -> [u32; 40] {
    let mut counts = [0u32; 40];
    let rd = || unsafe {
        (read_volatile(GPIO_IN_REG) as u64) | (((read_volatile(GPIO_IN1_REG) & 0xFF) as u64) << 32)
    };
    let mut prev = rd();
    let end = unsafe { esp::esp_timer_get_time() } + ms * 1000;
    let mut n: u64 = 0;
    loop {
        for _ in 0..1024 {
            let cur = rd();
            let mut d = cur ^ prev;
            prev = cur;
            while d != 0 {
                counts[d.trailing_zeros() as usize] += 1;
                d &= d - 1;
            }
        }
        n += 1024;
        if unsafe { esp::esp_timer_get_time() } >= end {
            break;
        }
    }
    info!("    ({} samples in {} ms ≈ {:.1} MHz sample rate)", n, ms, n as f32 / (ms as f32 * 1000.0));
    counts
}

fn show(label: &str, pins: &[i32], counts: &[u32; 40]) {
    let s: Vec<String> = pins.iter().map(|&p| format!("{p}:{}", counts[p as usize])).collect();
    info!("    {label} toggles  {}", s.join("  "));
}

// ---------------------------------------------------------------- Step A

fn step_a_power() -> Option<Vec<i32>> {
    info!("[Step A] Finding the power/reset pin...");
    for &p in &OUT_CANDIDATES {
        park(p, 1);
    }
    start_xclk(10_000_000);
    i2c_install();
    FreeRtos::delay_ms(200);

    if !probe() {
        warn!("  Sensor does not answer even with all pins HIGH — re-run pin_finder");
        return None;
    }

    let mut power = Vec::new();
    for &p in &OUT_CANDIDATES {
        unsafe { esp::gpio_set_level(p, 0) };
        FreeRtos::delay_ms(50);
        let acks = (0..5).filter(|_| probe()).count();
        unsafe { esp::gpio_set_level(p, 1) };
        FreeRtos::delay_ms(100);
        if acks == 0 {
            info!("  GPIO {p:>2} LOW -> sensor stops answering  <== power/reset pin");
            power.push(p);
        }
    }
    i2c_uninstall();
    stop_xclk();

    if power.is_empty() {
        warn!("  No single pin turned the sensor off — power may need several pins together");
        return None;
    }
    info!("  Power/reset pin(s) (must be HIGH): {:?}", power);
    Some(power)
}

// ---------------------------------------------------------------- Step B

fn step_b_sync(power: &[i32]) -> Option<(i32, i32, i32, Vec<i32>)> {
    info!("[Step B] Finding VSYNC / HREF / PCLK / data pins...");

    // power pins stay HIGH outputs; every other unknown pin becomes an input
    let mut watch: Vec<i32> = OUT_CANDIDATES
        .iter()
        .chain(INPUT_ONLY.iter())
        .copied()
        .filter(|p| !power.contains(p))
        .collect();
    watch.sort();
    for &p in power {
        park(p, 1);
    }
    for &p in &watch {
        make_input(p);
    }
    start_xclk(10_000_000);
    i2c_install();
    FreeRtos::delay_ms(100);

    // Minimal "start streaming" sequence: software reset, DVP on, enable output pins
    let ok = wr(0x3008, 0x82); // software reset
    FreeRtos::delay_ms(50);
    let ok = ok
        && wr(0x3103, 0x11) // system clock from pad (XCLK)
        && wr(0x300E, 0x58) // MIPI off, DVP on
        && wr(0x3017, 0x7F) // enable VSYNC, HREF, PCLK, D[9:6]
        && wr(0x3018, 0xFC) // enable D[5:0]
        && wr(0x503D, 0x83) // test pattern: solid black
        && wr(0x3008, 0x02); // wake up, stream
    if !ok {
        warn!("  Register writes failed");
        i2c_uninstall();
        stop_xclk();
        return None;
    }
    FreeRtos::delay_ms(500);

    info!("  Black test pattern (data lines should stay still):");
    let black = sample(3000); // long window: at power-on defaults VSYNC is < 1 frame/s
    show("black", &watch, &black);

    wr(0x503D, 0x80); // color bar test pattern
    FreeRtos::delay_ms(300);
    info!("  Color bar test pattern:");
    let bars = sample(1000);
    show("bars ", &watch, &bars);

    wr(0x503D, 0x00); // normal image
    FreeRtos::delay_ms(300);
    info!("  Live image:");
    let live = sample(1000);
    show("live ", &watch, &live);

    wr(0x3008, 0x42); // stop streaming
    i2c_uninstall();
    stop_xclk();

    let c = |p: i32| p as usize;

    // PCLK and HREF keep toggling during black (data lines don't): PCLK fastest, HREF next
    let mut sync: Vec<i32> = watch.iter().copied().filter(|&p| black[c(p)] > 100).collect();
    sync.sort_by_key(|&p| std::cmp::Reverse(black[c(p)]));
    if sync.len() < 2 {
        warn!("  Fewer than 2 pins toggle during black — sensor may not be streaming");
        return None;
    }
    let pclk = sync[0];
    let href = sync[1];

    // Data lines: busy with color bars / live image
    let mut data: Vec<i32> = watch
        .iter()
        .copied()
        .filter(|&p| p != pclk && p != href)
        .filter(|&p| bars[c(p)] > 1000 || live[c(p)] > 1000)
        .collect();
    data.sort();

    // VSYNC: one pulse per frame -> the leftover pin that toggled at all (but rarely)
    let vsync = watch
        .iter()
        .copied()
        .filter(|&p| p != pclk && p != href && !data.contains(&p))
        .map(|p| (p, black[c(p)] + bars[c(p)] + live[c(p)]))
        .filter(|&(_, n)| n > 0)
        .max_by_key(|&(_, n)| n)
        .map(|(p, _)| p);
    let Some(vsync) = vsync else {
        warn!("  No slow-toggling pin found for VSYNC");
        return None;
    };

    info!("  PCLK={pclk}  HREF={href}  VSYNC={vsync}");
    info!("  Data pins (order unknown yet): {:?}", data);
    if data.len() != 8 {
        warn!("  Expected 8 data pins, found {}", data.len());
        return None;
    }
    Some((vsync, href, pclk, data))
}

// ---------------------------------------------------------------- Step C

fn cam_config(vsync: i32, href: i32, pclk: i32, d: &[i32], fmt: camera::pixformat_t) -> camera::camera_config_t {
    camera::camera_config_t {
        pin_pwdn: -1,
        pin_reset: -1,
        pin_xclk: XCLK,
        __bindgen_anon_1: camera::camera_config_t__bindgen_ty_1 { pin_sccb_sda: SDA },
        __bindgen_anon_2: camera::camera_config_t__bindgen_ty_2 { pin_sccb_scl: SCL },
        pin_d0: d[0],
        pin_d1: d[1],
        pin_d2: d[2],
        pin_d3: d[3],
        pin_d4: d[4],
        pin_d5: d[5],
        pin_d6: d[6],
        pin_d7: d[7],
        pin_vsync: vsync,
        pin_href: href,
        pin_pclk: pclk,
        xclk_freq_hz: 20_000_000,
        ledc_timer: camera::ledc_timer_t_LEDC_TIMER_0,
        ledc_channel: camera::ledc_channel_t_LEDC_CHANNEL_0,
        pixel_format: fmt,
        frame_size: camera::framesize_t_FRAMESIZE_QVGA,
        jpeg_quality: 12,
        fb_count: 1,
        fb_location: camera::camera_fb_location_t_CAMERA_FB_IN_PSRAM,
        grab_mode: camera::camera_grab_mode_t_CAMERA_GRAB_WHEN_EMPTY,
        ..Default::default()
    }
}

/// Grab a grayscale frame and return candidate D0..D7 orders, most likely first
fn rank_bits(vsync: i32, href: i32, pclk: i32, data: &[i32]) -> Option<Vec<Vec<i32>>> {
    let cfg = cam_config(vsync, href, pclk, data, camera::pixformat_t_PIXFORMAT_GRAYSCALE);
    let err = unsafe { camera::esp_camera_init(&cfg) };
    if err != esp::ESP_OK {
        warn!("  esp_camera_init (grayscale) failed: 0x{err:x}");
        return None;
    }
    let mut result = None;
    for attempt in 0..5 {
        let fb = unsafe { camera::esp_camera_fb_get() };
        if fb.is_null() {
            warn!("  grayscale frame {attempt}: none (sync pins may be wrong)");
            continue;
        }
        let (buf, w, h) = unsafe {
            let f = &*fb;
            (std::slice::from_raw_parts(f.buf, f.len).to_vec(), f.width, f.height)
        };
        unsafe { camera::esp_camera_fb_return(fb) };
        if attempt < 2 {
            continue; // let auto-exposure settle
        }
        info!("  Got grayscale frame {}x{} ({} bytes)", w, h, buf.len());

        let mut counts = [0u32; 8];
        let mut add = |a: u8, b: u8| {
            let d = a ^ b;
            for (bit, c) in counts.iter_mut().enumerate() {
                *c += ((d >> bit) & 1) as u32;
            }
        };
        for i in 1..buf.len() {
            add(buf[i], buf[i - 1]);
        }
        for i in w..buf.len() {
            add(buf[i], buf[i - w]);
        }
        for (bit, c) in counts.iter().enumerate() {
            info!("    captured bit {bit} (GPIO {:>2}) changed {c} times", data[bit]);
        }
        let mut idx: Vec<usize> = (0..8).collect();
        idx.sort_by_key(|&i| std::cmp::Reverse(counts[i])); // most changes = real D0
        let ranked: Vec<i32> = idx.iter().map(|&i| data[i]).collect();
        info!("  Order from bit statistics (D0..D7): {:?}", ranked);

        let mut cands = smoothest_orders(&buf, w, data, 8);
        if !cands.contains(&ranked) {
            cands.push(ranked);
        }
        result = Some(cands);
        break;
    }
    unsafe { camera::esp_camera_deinit() };
    result
}

/// Try all 8! = 40320 bit orders in software. Real images are smooth (neighbour pixels
/// have similar values), so the correct order gives the smallest total neighbour difference.
/// Returns the `keep` best orders as GPIO lists (D0..D7).
fn smoothest_orders(buf: &[u8], w: usize, data: &[i32], keep: usize) -> Vec<Vec<i32>> {
    // Count neighbour pairs (a,b) once, so each permutation only scores distinct pairs
    let mut pairs = vec![0u32; 65536];
    let mut add = |a: u8, b: u8| {
        if a != b {
            let (lo, hi) = if a < b { (a, b) } else { (b, a) };
            pairs[(lo as usize) << 8 | hi as usize] += 1;
        }
    };
    for i in 1..buf.len() {
        add(buf[i], buf[i - 1]);
    }
    for i in w..buf.len() {
        add(buf[i], buf[i - w]);
    }
    let mut list: Vec<(u8, u8, u32)> = pairs
        .iter()
        .enumerate()
        .filter(|(_, &n)| n > 0)
        .map(|(k, &n)| ((k >> 8) as u8, k as u8, n))
        .collect();
    drop(pairs);
    list.sort_by_key(|&(_, _, n)| std::cmp::Reverse(n));
    list.truncate(6000);
    info!("  Scoring 40320 bit orders on {} distinct neighbour pairs...", list.len());

    // Heap's algorithm over perm: real bit r comes from captured bit perm[r]
    let mut perm = [0usize, 1, 2, 3, 4, 5, 6, 7];
    let mut c = [0usize; 8];
    let mut best: Vec<(u64, [usize; 8])> = Vec::new();
    let mut table = [0u8; 256];
    let mut score_perm = |perm: &[usize; 8], best: &mut Vec<(u64, [usize; 8])>| {
        for v in 0..256usize {
            let mut r = 0u8;
            for (bit, &src) in perm.iter().enumerate() {
                r |= (((v >> src) & 1) as u8) << bit;
            }
            table[v] = r;
        }
        let mut s: u64 = 0;
        for &(a, b, n) in &list {
            s += (table[a as usize] as i32 - table[b as usize] as i32).unsigned_abs() as u64 * n as u64;
        }
        if best.len() < keep || s < best.last().unwrap().0 {
            best.push((s, *perm));
            best.sort_by_key(|x| x.0);
            best.truncate(keep);
        }
    };
    score_perm(&perm, &mut best);
    let mut i = 0;
    let mut done = 1u32;
    while i < 8 {
        if c[i] < i {
            if i % 2 == 0 {
                perm.swap(0, i);
            } else {
                perm.swap(c[i], i);
            }
            score_perm(&perm, &mut best);
            done += 1;
            if done % 200 == 0 {
                FreeRtos::delay_ms(1); // keep the watchdog happy
            }
            c[i] += 1;
            i = 0;
        } else {
            c[i] = 0;
            i += 1;
        }
    }

    best.iter()
        .map(|(s, p)| {
            let order: Vec<i32> = p.iter().map(|&src| data[src]).collect();
            info!("    smoothness score {s:>10}  D0..D7 = {:?}", order);
            order
        })
        .collect()
}

/// Try a JPEG capture with this data-pin order. Returns JPEG size on success.
fn try_jpeg(vsync: i32, href: i32, pclk: i32, d: &[i32]) -> Option<usize> {
    let cfg = cam_config(vsync, href, pclk, d, camera::pixformat_t_PIXFORMAT_JPEG);
    if unsafe { camera::esp_camera_init(&cfg) } != esp::ESP_OK {
        return None;
    }
    let mut ok = None;
    for _ in 0..2 {
        let fb = unsafe { camera::esp_camera_fb_get() };
        if fb.is_null() {
            info!("    no JPEG frame returned");
            continue;
        }
        unsafe {
            let f = &*fb;
            let b = std::slice::from_raw_parts(f.buf, f.len.min(8));
            info!("    frame len={} first bytes={:02X?}", f.len, b);
        }
        let good = unsafe {
            let f = &*fb;
            let b = std::slice::from_raw_parts(f.buf, f.len);
            f.len > 500 && b[0] == 0xFF && b[1] == 0xD8 && b.windows(2).rev().take(64).any(|w| w == [0xFF, 0xD9])
        };
        let len = unsafe { (*fb).len };
        unsafe { camera::esp_camera_fb_return(fb) };
        if good {
            ok = Some(len);
            break;
        }
    }
    unsafe { camera::esp_camera_deinit() };
    ok
}

fn step_c_data_order(power: &[i32], vsync: i32, href: i32, pclk: i32, data: &[i32]) {
    info!("[Step C] Finding D0..D7 order...");
    for &p in power {
        park(p, 1);
    }

    let Some(cands) = rank_bits(vsync, href, pclk, data) else {
        return;
    };

    for (n, c) in cands.iter().enumerate() {
        if n == 1 {
            // keep driver logs for the first (most likely) candidate, then silence them
            unsafe { esp::esp_log_level_set(c"cam_hal".as_ptr(), esp::esp_log_level_t_ESP_LOG_NONE) };
        }
        info!("  JPEG test {}/{}: D0..D7 = {:?}", n + 1, cands.len(), c);
        if let Some(len) = try_jpeg(vsync, href, pclk, c) {
            info!("================ CONFIRMED ================");
            info!("  Valid JPEG captured ({len} bytes). Use this camera_config_t:");
            info!("    pin_pwdn: -1, pin_reset: {},   // must be HIGH to run", power[0]);
            info!("    pin_xclk: {XCLK}, pin_sccb_sda: {SDA}, pin_sccb_scl: {SCL},");
            info!("    pin_d0: {}, pin_d1: {}, pin_d2: {}, pin_d3: {},", c[0], c[1], c[2], c[3]);
            info!("    pin_d4: {}, pin_d5: {}, pin_d6: {}, pin_d7: {},", c[4], c[5], c[6], c[7]);
            info!("    pin_vsync: {vsync}, pin_href: {href}, pin_pclk: {pclk},");
            if power.len() > 1 {
                info!("    (also hold GPIO {:?} HIGH)", &power[1..]);
            }
            return;
        }
    }
    warn!("  No candidate order produced a valid JPEG");
}
