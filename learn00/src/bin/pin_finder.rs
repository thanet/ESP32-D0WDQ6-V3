//! Camera pin finder — diagnostic program (separate from the main app)
//!
//! Run:  cargo run --bin pin_finder
//!
//! Finds which GPIOs actually connect to the camera:
//!   Step 1: check which pins have an external pull-up resistor (I2C SDA/SCL usually do)
//!   Step 2: for every XCLK candidate × every (SDA, SCL) pair, send an I2C probe
//!           to the camera addresses (OV5640/OV3660 = 0x3C, OV2640 = 0x30)
//!           done twice: idle pins driven LOW, then HIGH (to cover both PWDN polarities)

use esp_idf_svc::{hal::delay::FreeRtos, log::EspLogger, sys as esp};
use log::{info, warn};

/// Pins that can be outputs and are not used by Flash (6-11), PSRAM (16,17) or UART0 (1,3).
/// GPIO 34-39 are input-only, so they can't be XCLK/SDA/SCL and are left out.
const CANDIDATES: [i32; 18] = [0, 2, 4, 5, 12, 13, 14, 15, 18, 19, 21, 22, 23, 25, 26, 27, 32, 33];

/// I2C addresses (7-bit) of common camera sensors
const CAMERA_ADDRS: [(u8, &str); 2] = [(0x3C, "OV5640/OV3660"), (0x30, "OV2640")];

const PORT: esp::i2c_port_t = esp::i2c_port_t_I2C_NUM_1;
const XCLK_HZ: u32 = 10_000_000;

struct Hit {
    idle_level: u32,
    xclk: i32,
    sda: i32,
    scl: i32,
    addr: u8,
    name: &'static str,
}

fn main() {
    esp::link_patches();
    EspLogger::initialize_default();

    // Silence driver warnings that would flood the output when pins get reconfigured repeatedly
    unsafe {
        for tag in [c"ledc", c"gpio", c"i2c", c"i2c.master"] {
            esp::esp_log_level_set(tag.as_ptr(), esp::esp_log_level_t_ESP_LOG_ERROR);
        }
    }

    info!("===== Camera pin finder =====");
    FreeRtos::delay_ms(500);

    pullup_scan();

    let mut hits: Vec<Hit> = Vec::new();
    for idle_level in [0u32, 1u32] {
        brute_force(idle_level, &mut hits);
    }

    // Step 3: a single ACK can be a fluke (e.g. SDA landed on a toggling camera data/clock line).
    // Re-test each hit many times and read the sensor's chip-ID register to confirm.
    info!("[Step 3] Verifying {} hit(s)...", hits.len());
    hits.retain(verify);

    info!("================ RESULTS ================");
    if hits.is_empty() {
        warn!("No camera found on any pin combination.");
        warn!("-> Check the ribbon cable (fully inserted, latch closed, correct side)");
        warn!("-> The camera module may be broken, or its power (PWDN) is on a pin outside the candidate list");
    } else {
        for h in &hits {
            info!(
                "FOUND {} @0x{:02X}: XCLK={} SDA={} SCL={} (idle pins={})",
                h.name,
                h.addr,
                h.xclk,
                h.sda,
                h.scl,
                if h.idle_level == 0 { "LOW" } else { "HIGH" }
            );
        }
        info!("Tip: if the same SDA/SCL appears with every XCLK, that sensor answers without XCLK —");
        info!("     use the pins from Board_Spec for XCLK, and use SDA/SCL from this result.");
        info!("Tip: idle pins=LOW works -> PWDN is active-high (normal). Only HIGH works -> PWDN is inverted.");
    }
    info!("Done. Press CTRL+C to exit the monitor.");

    loop {
        FreeRtos::delay_ms(10_000);
    }
}

/// Set a pin as an output at the given level (also disconnects any peripheral from the pin)
fn park(pin: i32, level: u32) {
    unsafe {
        esp::gpio_reset_pin(pin);
        esp::gpio_set_direction(pin, esp::gpio_mode_t_GPIO_MODE_OUTPUT);
        esp::gpio_set_level(pin, level);
    }
}

/// Step 1: set each pin as input with the internal pull-down.
/// If it still reads 1, an external pull-up resistor is present -> likely SDA/SCL
/// (or a strapping pin such as 0, 2, 12, 15, or a pin wired to the SD card)
fn pullup_scan() {
    let mut high = Vec::new();
    for &pin in &CANDIDATES {
        unsafe {
            esp::gpio_reset_pin(pin);
            esp::gpio_set_direction(pin, esp::gpio_mode_t_GPIO_MODE_INPUT);
            esp::gpio_set_pull_mode(pin, esp::gpio_pull_mode_t_GPIO_PULLDOWN_ONLY);
        }
        FreeRtos::delay_ms(2);
        if unsafe { esp::gpio_get_level(pin) } == 1 {
            high.push(pin.to_string());
        }
    }
    info!(
        "[Step 1] Pins with an external pull-up (SDA/SCL candidates): {}",
        if high.is_empty() { "none".to_string() } else { high.join(", ") }
    );
}

fn start_xclk(pin: i32) {
    unsafe {
        let timer = esp::ledc_timer_config_t {
            speed_mode: esp::ledc_mode_t_LEDC_LOW_SPEED_MODE,
            duty_resolution: esp::ledc_timer_bit_t_LEDC_TIMER_1_BIT,
            timer_num: esp::ledc_timer_t_LEDC_TIMER_0,
            freq_hz: XCLK_HZ,
            clk_cfg: esp::soc_periph_ledc_clk_src_legacy_t_LEDC_AUTO_CLK,
            deconfigure: false,
        };
        esp::ledc_timer_config(&timer);
        let ch = esp::ledc_channel_config_t {
            gpio_num: pin,
            speed_mode: esp::ledc_mode_t_LEDC_LOW_SPEED_MODE,
            channel: esp::ledc_channel_t_LEDC_CHANNEL_0,
            intr_type: esp::ledc_intr_type_t_LEDC_INTR_DISABLE,
            timer_sel: esp::ledc_timer_t_LEDC_TIMER_0,
            duty: 1, // 50% with 1-bit resolution
            hpoint: 0,
            ..Default::default()
        };
        esp::ledc_channel_config(&ch);
    }
}

fn stop_xclk(pin: i32, idle_level: u32) {
    unsafe {
        esp::ledc_stop(
            esp::ledc_mode_t_LEDC_LOW_SPEED_MODE,
            esp::ledc_channel_t_LEDC_CHANNEL_0,
            idle_level,
        );
    }
    park(pin, idle_level);
}

/// Send START + address + STOP; return true if the device ACKs
fn probe(addr: u8) -> bool {
    unsafe {
        let cmd = esp::i2c_cmd_link_create();
        esp::i2c_master_start(cmd);
        esp::i2c_master_write_byte(cmd, addr << 1, true);
        esp::i2c_master_stop(cmd);
        let rc = esp::i2c_master_cmd_begin(PORT, cmd, 2); // 2 ticks = ~20 ms
        esp::i2c_cmd_link_delete(cmd);
        rc == esp::ESP_OK
    }
}

/// Count how often a pin changes level on its own (we are not driving it).
/// A real SDA line sits still (HIGH); a camera data/PCLK/HREF line toggles.
fn count_toggles(pin: i32) -> u32 {
    unsafe {
        esp::gpio_reset_pin(pin);
        esp::gpio_set_direction(pin, esp::gpio_mode_t_GPIO_MODE_INPUT);
    }
    let mut last = unsafe { esp::gpio_get_level(pin) };
    let mut toggles = 0;
    for _ in 0..20_000 {
        let now = unsafe { esp::gpio_get_level(pin) };
        if now != last {
            toggles += 1;
            last = now;
        }
    }
    toggles
}

/// I2C write `wr` then read into `rd` (repeated start). Returns true on success.
fn write_read(addr: u8, wr: &[u8], rd: &mut [u8]) -> bool {
    unsafe {
        let cmd = esp::i2c_cmd_link_create();
        esp::i2c_master_start(cmd);
        esp::i2c_master_write_byte(cmd, addr << 1, true);
        for &b in wr {
            esp::i2c_master_write_byte(cmd, b, true);
        }
        if !rd.is_empty() {
            esp::i2c_master_start(cmd);
            esp::i2c_master_write_byte(cmd, (addr << 1) | 1, true);
            esp::i2c_master_read(
                cmd,
                rd.as_mut_ptr(),
                rd.len(),
                esp::i2c_ack_type_t_I2C_MASTER_LAST_NACK,
            );
        }
        esp::i2c_master_stop(cmd);
        let rc = esp::i2c_master_cmd_begin(PORT, cmd, 5);
        esp::i2c_cmd_link_delete(cmd);
        rc == esp::ESP_OK
    }
}

/// Step 3: re-create the hit's conditions, probe 20×, read chip ID
fn verify(h: &Hit) -> bool {
    info!(
        "  Checking {} @0x{:02X}: XCLK={} SDA={} SCL={} (idle={})",
        h.name, h.addr, h.xclk, h.sda, h.scl, h.idle_level
    );
    for &p in &CANDIDATES {
        park(p, h.idle_level);
    }
    FreeRtos::delay_ms(100);
    start_xclk(h.xclk);
    FreeRtos::delay_ms(20);

    let sda_toggles = count_toggles(h.sda);
    let scl_toggles = count_toggles(h.scl);
    info!("    pin activity (should be 0): SDA toggled {sda_toggles}x, SCL toggled {scl_toggles}x");

    let mut ok = false;
    unsafe {
        let mut conf = esp::i2c_config_t {
            mode: esp::i2c_mode_t_I2C_MODE_MASTER,
            sda_io_num: h.sda,
            scl_io_num: h.scl,
            sda_pullup_en: true,
            scl_pullup_en: true,
            ..Default::default()
        };
        conf.__bindgen_anon_1.master.clk_speed = 100_000;
        esp::i2c_param_config(PORT, &conf);
        if esp::i2c_driver_install(PORT, conf.mode, 0, 0, 0) == esp::ESP_OK {
            let acks = (0..20).filter(|_| probe(h.addr)).count();
            info!("    ACK {acks}/20");

            let mut id = [0u8; 2];
            let id_ok = if h.addr == 0x3C {
                // OV5640/OV3660: 16-bit register address, chip ID at 0x300A/0x300B
                write_read(h.addr, &[0x30, 0x0A], &mut id)
            } else {
                // OV2640: select sensor bank (0xFF=1), then PID at 0x0A/0x0B
                write_read(h.addr, &[0xFF, 0x01], &mut [])
                    && write_read(h.addr, &[0x0A], &mut id)
            };
            if id_ok {
                info!("    chip ID = 0x{:02X}{:02X}", id[0], id[1]);
            } else {
                info!("    chip ID read failed");
            }
            let id_real = id_ok && matches!((h.addr, id[0]), (0x3C, 0x56) | (0x3C, 0x36) | (0x30, 0x26));
            ok = acks >= 18 && id_real;
            info!("    => {}", if ok { "CONFIRMED real camera" } else { "false positive" });
            esp::i2c_driver_delete(PORT);
        }
    }
    stop_xclk(h.xclk, h.idle_level);
    ok
}

/// Step 2: try every combination with idle pins at `idle_level`
fn brute_force(idle_level: u32, hits: &mut Vec<Hit>) {
    info!(
        "[Step 2] Scanning with idle pins = {} (may take 1-2 minutes)...",
        if idle_level == 0 { "LOW" } else { "HIGH" }
    );

    // Drive every candidate pin to the idle level -> if PWDN is one of them, the sensor gets powered on/off
    for &p in &CANDIDATES {
        park(p, idle_level);
    }
    FreeRtos::delay_ms(100); // OV5640 needs ~20 ms+ after PWDN goes low

    let mut installed = false;
    let mut pairs_done = 0u32;

    for &xclk in &CANDIDATES {
        start_xclk(xclk);
        FreeRtos::delay_ms(5);
        let before = hits.len();

        for &sda in &CANDIDATES {
            for &scl in &CANDIDATES {
                if sda == scl || sda == xclk || scl == xclk {
                    continue;
                }

                unsafe {
                    if !installed {
                        let mut conf = esp::i2c_config_t {
                            mode: esp::i2c_mode_t_I2C_MODE_MASTER,
                            sda_io_num: sda,
                            scl_io_num: scl,
                            sda_pullup_en: true,
                            scl_pullup_en: true,
                            ..Default::default()
                        };
                        conf.__bindgen_anon_1.master.clk_speed = 100_000;
                        esp::i2c_param_config(PORT, &conf);
                        esp::i2c_driver_install(PORT, conf.mode, 0, 0, 0);
                        installed = true;
                    } else {
                        esp::i2c_set_pin(PORT, sda, scl, true, true, esp::i2c_mode_t_I2C_MODE_MASTER);
                    }
                }

                for &(addr, name) in &CAMERA_ADDRS {
                    if probe(addr) {
                        info!("  >>> ACK from 0x{addr:02X} ({name}): XCLK={xclk} SDA={sda} SCL={scl}");
                        hits.push(Hit { idle_level, xclk, sda, scl, addr, name });
                    }
                }

                // Return both pins to plain GPIO at the idle level before testing the next pair
                park(sda, idle_level);
                park(scl, idle_level);

                pairs_done += 1;
                if pairs_done % 64 == 0 {
                    FreeRtos::delay_ms(1); // let the idle task run (avoids watchdog)
                }
            }
        }

        stop_xclk(xclk, idle_level);
        info!(
            "  XCLK={xclk:>2} done ({} hits)",
            hits.len() - before
        );
    }

    if installed {
        unsafe {
            esp::i2c_driver_delete(PORT);
        }
    }
}
