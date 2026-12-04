use crate::{
    cmd::{self, Outcome, Program},
    system::home,
};
use ash::vk;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize, Default)]
pub struct Probe {
    pub status: String,
    pub detail: Option<String>,
    pub instance_version: Option<String>,
    pub devices: Vec<Device>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Device {
    pub name: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub kind: String,
    pub api_version: String,
    pub driver_name: Option<String>,
    pub driver_info: Option<String>,
    pub driver_version: String,
    pub vram: u64,
}

#[derive(Serialize)]
pub struct Icd {
    pub file: String,
    pub library: String,
    pub bits: Vec<u8>,
}

#[derive(Serialize)]
pub struct Vulkan {
    pub probe: Probe,
    pub loader64: Option<String>,
    pub loader32: Option<String>,
    pub icds: Vec<Icd>,
}

fn ver(v: u32) -> String {
    format!("{}.{}.{}", vk::api_version_major(v), vk::api_version_minor(v), vk::api_version_patch(v))
}

fn cstr(b: &[std::ffi::c_char]) -> String {
    let b: Vec<u8> = b.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
    String::from_utf8_lossy(&b).into_owned()
}

pub fn probe() -> Probe {
    let fail = |status: &str, detail: String| Probe { status: status.into(), detail: Some(detail), ..Default::default() };
    let entry = match unsafe { ash::Entry::load() } {
        Ok(e) => e,
        Err(e) => return fail("no-loader", e.to_string()),
    };
    let iv = unsafe { entry.try_enumerate_instance_version() }.ok().flatten().unwrap_or(vk::API_VERSION_1_0);
    let app = vk::ApplicationInfo::default().application_name(c"proton-doctor").api_version(iv.min(vk::API_VERSION_1_3));
    let inst = match unsafe { entry.create_instance(&vk::InstanceCreateInfo::default().application_info(&app), None) } {
        Ok(i) => i,
        Err(e) => return fail("error", format!("vkCreateInstance returned {e:?}")),
    };
    let pds = match unsafe { inst.enumerate_physical_devices() } {
        Ok(p) => p,
        Err(e) => {
            unsafe { inst.destroy_instance(None) };
            return fail("error", format!("vkEnumeratePhysicalDevices returned {e:?}"));
        }
    };
    let devices = pds
        .into_iter()
        .map(|pd| {
            let p = unsafe { inst.get_physical_device_properties(pd) };
            let mut drv = vk::PhysicalDeviceDriverProperties::default();
            let has_drv = iv >= vk::API_VERSION_1_1 && p.api_version >= vk::API_VERSION_1_2;
            if has_drv {
                let mut p2 = vk::PhysicalDeviceProperties2::default().push_next(&mut drv);
                unsafe { inst.get_physical_device_properties2(pd, &mut p2) };
            }
            let mem = unsafe { inst.get_physical_device_memory_properties(pd) };
            let vram = mem.memory_heaps[..mem.memory_heap_count as usize]
                .iter()
                .filter(|h| h.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL))
                .map(|h| h.size)
                .sum();
            let dv = p.driver_version;
            Device {
                name: cstr(&p.device_name),
                vendor_id: p.vendor_id,
                device_id: p.device_id,
                kind: match p.device_type {
                    vk::PhysicalDeviceType::DISCRETE_GPU => "discrete",
                    vk::PhysicalDeviceType::INTEGRATED_GPU => "integrated",
                    vk::PhysicalDeviceType::VIRTUAL_GPU => "virtual",
                    vk::PhysicalDeviceType::CPU => "cpu",
                    _ => "other",
                }
                .into(),
                api_version: ver(p.api_version),
                driver_name: has_drv.then(|| cstr(&drv.driver_name)).filter(|s| !s.is_empty()),
                driver_info: has_drv.then(|| cstr(&drv.driver_info)).filter(|s| !s.is_empty()),
                driver_version: if p.vendor_id == 0x10de {
                    format!("{}.{}.{}", dv >> 22, (dv >> 14) & 0xff, (dv >> 6) & 0xff)
                } else {
                    ver(dv)
                },
                vram,
            }
        })
        .collect();
    unsafe { inst.destroy_instance(None) };
    Probe { status: "ok".into(), detail: None, instance_version: Some(ver(iv)), devices }
}

pub(crate) const LIB64: &[&str] = &["/usr/lib/x86_64-linux-gnu", "/usr/lib64", "/usr/lib", "/lib64"];
pub(crate) const LIB32: &[&str] = &["/usr/lib32", "/usr/lib/i386-linux-gnu", "/usr/lib", "/lib32"];

pub(crate) fn elf_bits(p: &Path) -> Option<u8> {
    let mut h = [0u8; 5];
    fs::File::open(p).ok()?.read_exact(&mut h).ok()?;
    (&h[..4] == b"\x7fELF").then(|| if h[4] == 1 { 32 } else { 64 })
}

pub(crate) fn find_lib(name: &str, bits: u8) -> Option<PathBuf> {
    let dirs = if bits == 32 { LIB32 } else { LIB64 };
    dirs.iter().map(|d| Path::new(d).join(name)).find(|p| elf_bits(p) == Some(bits))
}

fn icds() -> Vec<Icd> {
    let dirs = [
        PathBuf::from("/etc/vulkan/icd.d"),
        PathBuf::from("/usr/local/share/vulkan/icd.d"),
        PathBuf::from("/usr/share/vulkan/icd.d"),
        home().join(".local/share/vulkan/icd.d"),
    ];
    let mut out: Vec<Icd> = dirs
        .iter()
        .flat_map(|d| fs::read_dir(d).into_iter().flatten().flatten())
        .filter_map(|e| {
            let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(e.path()).ok()?).ok()?;
            let library = v["ICD"]["library_path"].as_str()?.to_string();
            let bits = if library.starts_with('/') {
                elf_bits(Path::new(&library)).into_iter().collect()
            } else {
                [64, 32].into_iter().filter(|&b| find_lib(&library, b).is_some()).collect()
            };
            Some(Icd { file: e.path().display().to_string(), library, bits })
        })
        .collect();
    out.sort_by(|a, b| a.file.cmp(&b.file));
    out
}

pub fn detect(exe: &Path) -> Vulkan {
    let probe = match cmd::run(Program::VulkanProbe(exe)) {
        Outcome::Done { stdout, code } => stdout
            .lines()
            .rev()
            .find(|l| l.starts_with('{'))
            .and_then(|l| serde_json::from_str(l).ok())
            .unwrap_or_else(|| Probe {
                status: "error".into(),
                detail: Some(format!("The Vulkan check exited with code {} and no result", code.unwrap_or(-1))),
                ..Default::default()
            }),
        Outcome::Signal(sig) => Probe {
            status: "crashed".into(),
            detail: Some(format!("The Vulkan check was killed by signal {sig} while talking to the driver")),
            ..Default::default()
        },
        Outcome::Timeout => Probe {
            status: "timeout".into(),
            detail: Some("The Vulkan check did not finish within 15 seconds".into()),
            ..Default::default()
        },
        Outcome::Missing => Probe { status: "unavailable".into(), ..Default::default() },
    };
    let path = |b| find_lib("libvulkan.so.1", b).map(|p| p.display().to_string());
    Vulkan { probe, loader64: path(64), loader32: path(32), icds: icds() }
}
