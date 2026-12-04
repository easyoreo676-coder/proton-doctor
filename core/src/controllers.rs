use crate::system::read;
use serde::Serialize;
use std::{ffi::CString, fs, path::Path};

#[derive(Serialize, Clone)]
pub struct Controller {
    pub name: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub bus: &'static str,
    pub hidraw: Vec<String>,
    pub hidraw_ok: bool,
    pub joystick: bool,
}

#[derive(Serialize)]
pub struct Controllers {
    pub devices: Vec<Controller>,
    pub uinput: Option<bool>,
    pub rules: Vec<String>,
    pub modules: Vec<String>,
    pub xbox_adapter: bool,
}

pub const STEAM_INPUT: &[u16] = &[0x28de, 0x054c, 0x057e, 0x2dc8, 0x0e6f, 0x0f0d, 0x20d6, 0x0079, 0x2563, 0x3537];
const WORDS: &[&str] = &["controller", "gamepad", "joystick", "xbox", "wheel", "dualsense", "dualshock", "joy-con", "8bitdo", "arcade stick", "fight stick"];
const XBOX_ADAPTERS: &[u16] = &[0x02e6, 0x02fe, 0x091e];

fn rw(p: &str) -> bool {
    CString::new(p).is_ok_and(|c| unsafe { libc::access(c.as_ptr(), libc::R_OK | libc::W_OK) == 0 })
}

fn is_controller(vendor: u16, name: &str) -> bool {
    let n = name.to_lowercase();
    (STEAM_INPUT.contains(&vendor) && !n.contains("audio") && !n.contains("hmd")) || WORDS.iter().any(|w| n.contains(w))
}

fn joysticks() -> Vec<String> {
    read("/proc/bus/input/devices")
        .unwrap_or_default()
        .split("\n\n")
        .filter(|b| b.lines().any(|l| l.starts_with("H:") && l.split_whitespace().any(|t| t.starts_with("js"))))
        .filter_map(|b| b.lines().find_map(|l| l.strip_prefix("N: Name=")).map(|n| n.trim_matches('"').to_string()))
        .collect()
}

pub fn detect() -> Controllers {
    let js = joysticks();
    let mut devices: Vec<Controller> = Vec::new();
    let mut xbox_adapter = false;
    let mut nodes: Vec<_> = fs::read_dir("/sys/class/hidraw").into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    nodes.sort();
    for node in nodes {
        let ev = read(format!("/sys/class/hidraw/{node}/device/uevent")).unwrap_or_default();
        let get = |k: &str| ev.lines().find_map(|l| l.strip_prefix(k)).map(str::to_string);
        let (Some(id), Some(name)) = (get("HID_ID="), get("HID_NAME=")) else { continue };
        let parts: Vec<u32> = id.split(':').filter_map(|p| u32::from_str_radix(p, 16).ok()).collect();
        let [bus, vendor, product] = parts[..] else { continue };
        let (vendor, product) = (vendor as u16, product as u16);
        if vendor == 0x045e && XBOX_ADAPTERS.contains(&product) {
            xbox_adapter = true;
        }
        if !is_controller(vendor, &name) {
            continue;
        }
        let dev = format!("/dev/{node}");
        let ok = rw(&dev);
        match devices.iter_mut().find(|d| d.vendor_id == vendor && d.product_id == product && d.name == name) {
            Some(d) => {
                d.hidraw.push(dev);
                d.hidraw_ok &= ok;
            }
            None => devices.push(Controller {
                joystick: js.iter().any(|j| j == &name || name.contains(j.as_str()) || j.contains(name.as_str())),
                name,
                vendor_id: vendor,
                product_id: product,
                bus: match bus {
                    3 => "USB",
                    5 => "Bluetooth",
                    _ => "Other",
                },
                hidraw: vec![dev],
                hidraw_ok: ok,
            }),
        }
    }
    for j in js {
        if !devices.iter().any(|d| d.joystick && (d.name == j || d.name.contains(&j) || j.contains(&d.name))) {
            devices.push(Controller { name: j, vendor_id: 0, product_id: 0, bus: "Other", hidraw: vec![], hidraw_ok: true, joystick: true });
        }
    }
    let rules = ["/usr/lib/udev/rules.d", "/lib/udev/rules.d", "/etc/udev/rules.d", "/usr/local/lib/udev/rules.d"]
        .iter()
        .flat_map(|d| fs::read_dir(d).into_iter().flatten().flatten())
        .filter_map(|e| e.path().canonicalize().ok())
        .map(|p| p.display().to_string())
        .filter(|p| {
            let n = p.to_lowercase();
            n.contains("steam-input") || n.contains("steam-devices") || n.contains("game-devices") || n.contains("gamecontroller")
        })
        .fold(Vec::new(), |mut v: Vec<String>, p| {
            if !v.contains(&p) {
                v.push(p);
            }
            v
        });
    let modules = ["xone_gip", "xone_wired", "xone_dongle", "xpadneo", "hid_xpadneo", "xpad", "hid_playstation", "hid_nintendo", "hid_steam", "uinput"].iter().filter(|m| Path::new("/sys/module").join(m).exists()).map(|m| m.to_string()).collect();
    Controllers { devices, uinput: Path::new("/dev/uinput").exists().then(|| rw("/dev/uinput")), rules, modules, xbox_adapter }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spots_controllers_not_mice() {
        assert!(is_controller(0x054c, "Sony Interactive Entertainment DualSense Wireless Controller"));
        assert!(is_controller(0x045e, "Microsoft Xbox Wireless Controller"));
        assert!(!is_controller(0x046d, "Logitech G305"));
        assert!(!is_controller(0x045e, "Microsoft Sculpt Keyboard"));
        assert!(is_controller(0x046d, "Logitech G29 Driving Force Racing Wheel"));
    }
}
