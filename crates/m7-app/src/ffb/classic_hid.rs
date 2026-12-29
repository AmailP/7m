//! Wheels that speak the classic Logitech force-feedback protocol (G29 and its
//! predecessors), written as raw HID output reports with hidapi. The same bytes on every
//! system.
//!
//! Protocol (from the Linux driver `drivers/hid/hid-lg4ff.c`): every command is a 7-byte
//! output report without a report id (hidapi needs a leading 0x00, which it strips).
//! - constant force, slot 1:      `11 08 xx 80 00 00 00`, xx = 0x80 + level (0x80 = none)
//! - stop slot 1:                 `13 00 00 00 00 00 00`
//! - autocentre spring off:       `f5 00 00 00 00 00 00`
//! - autocentre spring on:        `14 00 00 00 00 00 00` (after `fe 0d a a b 00 00` sets it)
//! - rotation range (G25 family): `f8 81 lo hi 00 00 00`, range in degrees, little endian
//! The kernel sends `xx` unchanged from the Linux level, and does not say which way it
//! turns the wheel; see `encode_force` for the default and the Test / invert calibration.

#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
use super::device::{Caps, FfbDevice};
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
use super::writer::{test_pulse, TEST_LEVEL};
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
use bevy::platform::time::Instant;
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
use std::time::Duration;

pub const LOGITECH: u16 = 0x046d;

/// Range command style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeCmd {
    /// `f8 81 lo hi` (G25, DFGT, G27, G29).
    G25,
    /// Driving Force Pro uses a different two-step command; not sent.
    None,
}

/// Peak torque of the G29 [Nm]: the maker's product page gives "2.3 Nm" for the G29 / G920
/// family (read 19 December 2026; stated without a "peak" or "maximum" qualifier; not
/// measured by us). It replaces the 2.1 Nm used before, which had no stated basis.
pub const G29_PEAK_NM: f32 = 2.3;

/// Wheels driven by hid-lg4ff with the classic protocol, in native mode: (product id, name,
/// range command, peak torque [Nm]). Not included: G920 (c262) and G923 (c266 / c267 /
/// c26e) speak HID++ (hid-logitech-hidpp), not this; a G29 in PS3 compatibility mode
/// enumerates as another id and needs the mode switch.
pub const SUPPORTED: &[(u16, &str, RangeCmd, f32)] = &[
    (0xc24f, "G29", RangeCmd::G25, G29_PEAK_NM),
    // ASSUMED: the same peak torque as the G29, for lack of a stated figure.
    (0xc29b, "G27", RangeCmd::G25, G29_PEAK_NM),
    // ASSUMED: as the G29 (no stated figure).
    (0xc299, "G25", RangeCmd::G25, G29_PEAK_NM),
    // ASSUMED: as the G29 (no stated figure).
    (0xc29a, "Driving Force GT", RangeCmd::G25, G29_PEAK_NM),
    // ASSUMED: as the G29 (no stated figure).
    (0xc298, "Driving Force Pro", RangeCmd::None, G29_PEAK_NM),
];

/// A supported wheel: (name, range command, peak torque [Nm]).
pub fn supported(vid: u16, pid: u16) -> Option<(&'static str, RangeCmd, f32)> {
    if vid != LOGITECH {
        return None;
    }
    SUPPORTED
        .iter()
        .find(|s| s.0 == pid)
        .map(|s| (s.1, s.2, s.3))
}

/// Settings key for a device ("046d:c24f").
pub fn device_key(vid: u16, pid: u16) -> String {
    format!("{vid:04x}:{pid:04x}")
}

/// Constant-force byte for a force (positive = turn the wheel right).
///
/// Default direction: byte above 0x80 turns the wheel LEFT. Reasoning: hid-lg4ff sends
/// `0x80 + x` with `x = level * sin(direction)` (ff-memless); Linux direction 0x4000 is
/// "left" and SDL maps a +X (east) force, i.e. a force coming from the right, to 0x4000.
///
/// The force is on in this direction from the first start, without a question. Basis: the
/// owner's G29 on macOS, whose direction test was answered "felt left then right" twice, last on
/// 29 December 2026, with nothing inverted; the bytes are the same on every system. No one has
/// felt the G27, G25, Driving Force GT or Driving Force Pro. For them it is assumed: the Linux
/// driver sends every wheel of the family this one command, with no sign of a model's own
/// (`hid-lg4ff.c`, `lg4ff_play`, read 29 December 2026). The direction test in the Controller tab
/// turns it round for a wheel that pulls the wrong way.
pub fn encode_force(force_right: f32, invert: bool) -> u8 {
    if !force_right.is_finite() {
        return 0x80;
    }
    let f = force_right.clamp(-1.0, 1.0);
    let s = if invert { f } else { -f };
    let x = 128.0 + (s * 127.0).round();
    x.clamp(1.0, 255.0) as u8
}

/// The 7-byte command for a force (stop when it rounds to none).
pub fn force_report(force_right: f32, invert: bool) -> [u8; 7] {
    let b = encode_force(force_right, invert);
    if b == 0x80 {
        [0x13, 0, 0, 0, 0, 0, 0]
    } else {
        [0x11, 0x08, b, 0x80, 0, 0, 0]
    }
}

pub fn range_report(deg: u16) -> [u8; 7] {
    let d = deg.clamp(40, 900);
    [0xf8, 0x81, (d & 0xff) as u8, (d >> 8) as u8, 0, 0, 0]
}

pub const STOP: [u8; 7] = [0x13, 0, 0, 0, 0, 0, 0];
pub const AUTOCENTRE_OFF: [u8; 7] = [0xf5, 0, 0, 0, 0, 0, 0];
/// Re-activate the firmware autocentre spring (its own parameters).
pub const AUTOCENTRE_ON: [u8; 7] = [0x14, 0, 0, 0, 0, 0, 0];

/// An open wheel of the family.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
pub struct ClassicHid {
    dev: hidapi::HidDevice,
    key: String,
    description: String,
    range: RangeCmd,
    peak_nm: f32,
    /// Last force report written (an identical one is not sent again).
    last: Option<[u8; 7]>,
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
impl ClassicHid {
    fn write(&self, r: &[u8; 7]) -> Result<bool, String> {
        write(&self.dev, r).map(|n| n > 0)
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
impl FfbDevice for ClassicHid {
    fn caps(&self) -> Caps {
        Caps {
            description: self.description.clone(),
            key: self.key.clone(),
            peak_nm: self.peak_nm,
            constant_force: true,
            range: self.range == RangeCmd::G25,
            autocentre: true,
        }
    }

    fn set_force(&mut self, right: f32) -> Result<bool, String> {
        // (The writer has applied the direction calibration already.)
        let r = force_report(right, false);
        if self.last == Some(r) {
            return Ok(false);
        }
        self.last = Some(r);
        self.write(&r)
    }

    fn set_range(&mut self, deg: u16) -> Result<bool, String> {
        if self.range != RangeCmd::G25 {
            return Ok(false);
        }
        self.write(&range_report(deg))
    }

    fn set_autocentre(&mut self, on: bool) -> Result<bool, String> {
        self.write(if on { &AUTOCENTRE_ON } else { &AUTOCENTRE_OFF })
    }

    fn stop(&mut self) -> Result<bool, String> {
        self.last = Some(STOP);
        self.write(&STOP)
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
fn write(dev: &hidapi::HidDevice, r: &[u8; 7]) -> Result<usize, String> {
    // No report id on this device: hidapi wants 0x00 first and strips it.
    let mut buf = [0u8; 8];
    buf[1..].copy_from_slice(r);
    dev.write(&buf).map_err(|e| e.to_string())
}

/// An opened wheel: device, settings key, description, range command, peak torque.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
type Opened = (hidapi::HidDevice, String, String, RangeCmd, f32);

/// First supported Logitech wheel.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
fn open_wheel(api: &mut hidapi::HidApi) -> Result<Opened, String> {
    api.refresh_devices().map_err(|e| e.to_string())?;
    let mut seen = Vec::new();
    // A wheel exposes several HID collections (on macOS the G29 has two vendor-page ones
    // that reject these reports); the joystick / game-pad collection takes the FFB
    // commands, as on Linux. Try it first.
    let mut list: Vec<&hidapi::DeviceInfo> = api.device_list().collect();
    list.sort_by_key(|d| !(d.usage_page() == 0x01 && matches!(d.usage(), 0x04 | 0x05 | 0x08)));
    for d in list {
        if d.vendor_id() != LOGITECH {
            continue;
        }
        seen.push(format!("{:04x}:{:04x}", d.vendor_id(), d.product_id()));
        if let Some((name, range, peak)) = supported(d.vendor_id(), d.product_id()) {
            let desc = format!(
                "{name} ({}, {})",
                device_key(d.vendor_id(), d.product_id()),
                d.product_string().unwrap_or("?")
            );
            return match d.open_device(api) {
                Ok(dev) => Ok((
                    dev,
                    device_key(d.vendor_id(), d.product_id()),
                    desc,
                    range,
                    peak,
                )),
                Err(e) => Err(format!("found {desc} but could not open it: {e}")),
            };
        }
    }
    if seen.is_empty() {
        Err("no Logitech HID device found".into())
    } else {
        Err(format!(
            "no supported Logitech wheel (seen {})",
            seen.join(", ")
        ))
    }
}

/// Why no wheel was opened.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
pub enum FindError {
    /// The system's HID access failed.
    NoHid(String),
    /// HID works; no supported wheel (or it could not be opened).
    NotFound(String),
}

/// Looks for a wheel of the family (the HID context is made once and kept).
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
#[derive(Default)]
pub struct Finder {
    api: Option<hidapi::HidApi>,
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
impl Finder {
    pub fn open(&mut self) -> Result<ClassicHid, FindError> {
        if self.api.is_none() {
            self.api = Some(hidapi::HidApi::new().map_err(|e| FindError::NoHid(e.to_string()))?);
        }
        let api = self.api.as_mut().expect("made above");
        let (dev, key, description, range, peak_nm) =
            open_wheel(api).map_err(FindError::NotFound)?;
        Ok(ClassicHid {
            dev,
            key,
            description,
            range,
            peak_nm,
            last: None,
        })
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
/// `--ffb-test`: list Logitech HID devices, open the wheel, play the direction test
/// (`test_pulse`), stop, restore the spring. Returns success.
pub fn cli_test(invert: bool) -> bool {
    let mut api = match hidapi::HidApi::new() {
        Ok(a) => a,
        Err(e) => {
            println!("ffb-test: HID unavailable: {e}");
            return false;
        }
    };
    for d in api.device_list().filter(|d| d.vendor_id() == LOGITECH) {
        println!(
            "ffb-test: found {:04x}:{:04x} \"{}\" interface {} usage {:04x}:{:04x}{}",
            d.vendor_id(),
            d.product_id(),
            d.product_string().unwrap_or("?"),
            d.interface_number(),
            d.usage_page(),
            d.usage(),
            if supported(d.vendor_id(), d.product_id()).is_some() {
                " (supported)"
            } else {
                ""
            }
        );
    }
    let (dev, _, desc, _, _) = match open_wheel(&mut api) {
        Ok(x) => x,
        Err(e) => {
            println!("ffb-test: {e}");
            return false;
        }
    };
    println!("ffb-test: opened {desc}; invert {invert}");
    let mut ok = true;
    let mut send = |what: &str, r: &[u8; 7]| match write(&dev, r) {
        Ok(n) => println!("ffb-test: {what:<22} {:02x?} -> wrote {n} bytes", r),
        Err(e) => {
            ok = false;
            println!("ffb-test: {what:<22} {:02x?} -> error: {e}", r);
        }
    };
    send("autocentre off", &AUTOCENTRE_OFF);
    let t0 = Instant::now();
    let mut last = None;
    let pct = TEST_LEVEL * 100.0;
    while let Some(f) = test_pulse(t0.elapsed().as_secs_f32()) {
        let r = force_report(f, invert);
        if last != Some(r) {
            let what = if f < 0.0 {
                format!("pull LEFT {pct:.0} %")
            } else if f > 0.0 {
                format!("pull RIGHT {pct:.0} %")
            } else {
                "no force".to_string()
            };
            send(&what, &r);
            last = Some(r);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    send("stop", &STOP);
    send("autocentre on", &AUTOCENTRE_ON);
    println!(
        "ffb-test: {}",
        if ok {
            "done: did the wheel pull left, then right?"
        } else {
            "writes failed"
        }
    );
    ok
}

/// The web build and iOS: no HID access, so no wheel test.
#[cfg(any(target_arch = "wasm32", target_os = "ios"))]
pub fn cli_test(_invert: bool) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn force_bytes_and_sign() {
        // None -> stop command.
        assert_eq!(force_report(0.0, false), STOP);
        assert_eq!(force_report(0.001, false), STOP);
        // Default: right force -> byte below 0x80 (byte above 0x80 turns left).
        assert_eq!(force_report(1.0, false), [0x11, 0x08, 0x01, 0x80, 0, 0, 0]);
        assert_eq!(force_report(-1.0, false), [0x11, 0x08, 0xff, 0x80, 0, 0, 0]);
        assert_eq!(encode_force(0.5, false), 0x80 - 64);
        // Invert flips around 0x80.
        assert_eq!(encode_force(0.5, true), 0x80 + 64);
        assert_eq!(encode_force(-0.2, true), 0x80 - 25);
        assert_eq!(encode_force(9.0, true), 0xff);
        assert_eq!(encode_force(f32::NAN, false), 0x80);
        assert_eq!(range_report(900), [0xf8, 0x81, 0x84, 0x03, 0, 0, 0]);
        assert_eq!(range_report(2000)[2..4], [0x84, 0x03]);
        assert_eq!(supported(0x046d, 0xc24f).map(|s| s.0), Some("G29"));
        assert!(supported(0x046d, 0xc262).is_none(), "G920 is HID++");
        assert!(supported(0x045e, 0xc24f).is_none());
    }

    #[test]
    fn every_wheel_has_its_peak_torque() {
        // The G29's from the maker's figure; the others assumed equal (see the table).
        assert_eq!(supported(0x046d, 0xc24f).map(|s| s.2), Some(2.3));
        for row in SUPPORTED {
            assert!(row.3 > 0.0 && row.3.is_finite(), "{}", row.1);
        }
    }

    #[test]
    fn writer_invert_gives_the_same_reports() {
        // Before: the thread sent `force_report(force, invert)`. Now the writer negates the
        // force for an inverted wheel and the device encodes what it is handed with
        // `force_report(_, false)`. The two give the same bytes for every force the writer
        // makes, pulses included.
        use crate::ffb::fake::Fake;
        use crate::ffb::writer::{Command, WriterCore};
        for i in -90..=90 {
            let target = i as f32 / 100.0;
            let mut core = WriterCore::default();
            let mut dev = Fake::new(2.3);
            let cmd = Command {
                target,
                active: true,
                enabled: true,
                invert: true,
                ..Command::idle()
            };
            for step in 0..700 {
                // A test pulse now and then, the steering force otherwise.
                let test = (step % 97 == 0).then_some(0.1 + (step % 3) as f32 * 0.3);
                let out = core.step(0.002, &cmd, 0.0, test, &mut dev).unwrap();
                let sent = *dev.log.lock().unwrap().forces().last().unwrap();
                assert_eq!(
                    force_report(sent, false),
                    force_report(out.force, true),
                    "target {target} step {step}"
                );
            }
        }
        assert_eq!(force_report(-f32::NAN, false), force_report(f32::NAN, true));
    }
}
