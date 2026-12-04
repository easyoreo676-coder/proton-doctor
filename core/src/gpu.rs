use crate::{
    cmd::{self, Outcome, Program},
    system::read,
    vulkan::Vulkan,
};
use serde::Serialize;
use std::fs;

#[derive(Serialize)]
pub struct Gpu {
    pub slot: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub vendor: String,
    pub name: String,
    pub driver: Option<String>,
    pub driver_version: Option<String>,
    pub userspace_version: Option<String>,
    pub primary: bool,
    pub vram: Option<u64>,
}

#[derive(Serialize)]
pub struct OpenGl {
    pub vendor: Option<String>,
    pub renderer: Option<String>,
    pub version: Option<String>,
}

fn hex(s: Option<String>) -> Option<u32> {
    u32::from_str_radix(s?.trim_start_matches("0x"), 16).ok()
}

fn pci_names(ids: &str, vendor: u32, device: u32) -> (Option<String>, Option<String>) {
    let v = format!("{vendor:04x}  ");
    let d = format!("\t{device:04x}  ");
    let mut lines = ids.lines().skip_while(|l| !l.starts_with(&v));
    let Some(vl) = lines.next() else { return (None, None) };
    let dev = lines
        .take_while(|l| l.starts_with('\t') || l.starts_with('#') || l.is_empty())
        .find_map(|l| l.strip_prefix(&d))
        .map(|n| match (n.rfind('['), n.rfind(']')) {
            (Some(a), Some(b)) if b > a => n[a + 1..b].to_string(),
            _ => n.to_string(),
        });
    (Some(vl[v.len()..].to_string()), dev)
}

pub fn vendor_name(id: u32) -> Option<&'static str> {
    match id {
        0x10de => Some("NVIDIA"),
        0x1002 => Some("AMD"),
        0x8086 => Some("Intel"),
        _ => None,
    }
}

pub fn nvidia_userspace() -> Option<String> {
    ["/usr/lib", "/usr/lib64", "/usr/lib/x86_64-linux-gnu"].iter().find_map(|d| {
        fs::read_dir(d).ok()?.flatten().find_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.strip_prefix("libnvidia-glcore.so.").filter(|v| v.contains('.')).map(String::from)
        })
    })
}

pub fn detect(vk: &Vulkan) -> Vec<Gpu> {
    let ids = ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids", "/usr/share/pci.ids"]
        .iter()
        .find_map(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    let mut out: Vec<Gpu> = fs::read_dir("/sys/bus/pci/devices")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !read(p.join("class"))?.starts_with("0x03") {
                return None;
            }
            let (vendor_id, device_id) = (hex(read(p.join("vendor")))?, hex(read(p.join("device")))?);
            let (pv, pd) = pci_names(&ids, vendor_id, device_id);
            let driver = fs::read_link(p.join("driver")).ok().and_then(|l| Some(l.file_name()?.to_string_lossy().into_owned()));
            let vkd = vk.probe.devices.iter().find(|d| d.vendor_id == vendor_id && d.device_id == device_id);
            let nvidia = driver.as_deref() == Some("nvidia");
            Some(Gpu {
                slot: e.file_name().to_string_lossy().into_owned(),
                vendor: vendor_name(vendor_id).map(String::from).or(pv).unwrap_or_else(|| format!("{vendor_id:04x}")),
                name: vkd.map(|d| d.name.clone()).or(pd).unwrap_or_else(|| format!("Device {device_id:04x}")),
                driver_version: if nvidia {
                    read("/sys/module/nvidia/version")
                } else {
                    vkd.and_then(|d| d.driver_info.clone())
                },
                userspace_version: if nvidia {
                    vkd.and_then(|d| d.driver_info.clone()).or_else(nvidia_userspace)
                } else {
                    None
                },
                vram: read(p.join("mem_info_vram_total")).and_then(|v| v.parse().ok()).or(vkd.map(|d| d.vram)),
                primary: read(p.join("boot_vga")).as_deref() == Some("1"),
                vendor_id,
                device_id,
                driver,
            })
        })
        .collect();
    out.sort_by_key(|g| !g.primary);
    out
}

pub fn opengl() -> Option<OpenGl> {
    let Outcome::Done { stdout, code: Some(0) } = cmd::run(Program::GlxInfo) else { return None };
    let f = |k: &str| stdout.lines().find_map(|l| l.trim().strip_prefix(k)).map(|v| v.trim().to_string());
    Some(OpenGl {
        vendor: f("OpenGL vendor string:"),
        renderer: f("OpenGL renderer string:"),
        version: f("OpenGL core profile version string:").or_else(|| f("OpenGL version string:")),
    })
}

pub fn has_32bit_driver(driver: &str, vk: &Vulkan) -> Option<bool> {
    let keys: &[&str] = match driver {
        "nvidia" => &["nvidia"],
        "amdgpu" | "radeon" => &["radeon", "amd"],
        "i915" | "xe" => &["intel"],
        "nouveau" => &["nouveau"],
        _ => return None,
    };
    let icds: Vec<_> = vk
        .icds
        .iter()
        .filter(|i| keys.iter().any(|k| i.file.rsplit('/').next().unwrap_or_default().contains(k)))
        .collect();
    (!icds.is_empty()).then(|| icds.iter().any(|i| i.bits.contains(&32)))
}
