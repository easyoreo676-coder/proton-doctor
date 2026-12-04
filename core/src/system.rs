use serde::Serialize;
use std::{collections::HashSet, ffi::CString, fs, os::unix::ffi::OsStrExt, path::Path};

pub(crate) fn read(p: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(p).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub(crate) fn home() -> std::path::PathBuf {
    std::env::var_os("HOME").map(Into::into).unwrap_or_else(|| "/".into())
}

pub(crate) fn space(p: &Path) -> Option<(u64, u64)> {
    let c = CString::new(p.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    let f = s.f_frsize as u64;
    Some((s.f_blocks as u64 * f, s.f_bavail as u64 * f))
}

pub(crate) fn writable(p: &Path) -> bool {
    CString::new(p.as_os_str().as_bytes()).is_ok_and(|c| unsafe { libc::access(c.as_ptr(), libc::W_OK) } == 0)
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Family {
    Arch,
    Debian,
    Fedora,
    Suse,
    Other,
}

#[derive(Serialize)]
pub struct Os {
    pub name: String,
    pub id: String,
    pub version: Option<String>,
    pub family: Family,
    pub ubuntu: bool,
    pub kernel: String,
    pub desktop: Option<String>,
    pub session: Option<String>,
    pub xwayland: bool,
}

pub fn family(id: &str, like: &str) -> (Family, bool) {
    let words = format!("{id} {like}");
    let has = |w: &[&str]| words.split_whitespace().any(|x| w.contains(&x));
    let f = if has(&["arch"]) {
        Family::Arch
    } else if has(&["suse", "opensuse"]) || id.starts_with("opensuse") {
        Family::Suse
    } else if has(&["fedora", "rhel"]) {
        Family::Fedora
    } else if has(&["debian", "ubuntu"]) {
        Family::Debian
    } else {
        Family::Other
    };
    (f, has(&["ubuntu"]))
}

pub fn os() -> Os {
    let rel = read("/etc/os-release").or_else(|| read("/usr/lib/os-release")).unwrap_or_default();
    let kv = |k: &str| {
        rel.lines()
            .find_map(|l| l.strip_prefix(k)?.strip_prefix('='))
            .map(|v| v.trim_matches(|c| c == '"' || c == '\'').to_string())
    };
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let id = kv("ID").unwrap_or_else(|| "linux".into());
    let (family, ubuntu) = family(&id, &kv("ID_LIKE").unwrap_or_default());
    let session = env("XDG_SESSION_TYPE")
        .filter(|s| s != "tty")
        .or_else(|| env("WAYLAND_DISPLAY").map(|_| "wayland".into()))
        .or_else(|| env("DISPLAY").map(|_| "x11".into()));
    Os {
        name: kv("NAME").unwrap_or_else(|| "Linux".into()),
        version: kv("VERSION").or_else(|| kv("VERSION_ID")).or_else(|| kv("BUILD_ID")),
        family,
        ubuntu,
        id,
        kernel: read("/proc/sys/kernel/osrelease").unwrap_or_default(),
        desktop: env("XDG_CURRENT_DESKTOP").or_else(|| env("DESKTOP_SESSION")),
        xwayland: session.as_deref() == Some("wayland") && env("DISPLAY").is_some(),
        session,
    }
}

#[derive(Serialize)]
pub struct Cpu {
    pub model: String,
    pub cores: usize,
    pub threads: usize,
    pub max_mhz: Option<u64>,
    pub governor: Option<String>,
}

pub fn cpu() -> Cpu {
    let info = read("/proc/cpuinfo").unwrap_or_default();
    let field = |k: &str| {
        info.lines().find_map(|l| {
            let (a, b) = l.split_once(':')?;
            (a.trim() == k).then(|| b.trim().to_string())
        })
    };
    let mut cores = HashSet::new();
    let mut phys = String::new();
    let mut threads = 0;
    for (a, b) in info.lines().filter_map(|l| l.split_once(':')) {
        match a.trim() {
            "processor" => threads += 1,
            "physical id" => phys = b.trim().into(),
            "core id" => {
                cores.insert((phys.clone(), b.trim().to_string()));
            }
            _ => {}
        }
    }
    let cpu0 = Path::new("/sys/devices/system/cpu/cpu0/cpufreq");
    Cpu {
        model: field("model name").or_else(|| field("Hardware")).unwrap_or_else(|| "Unknown processor".into()),
        cores: if cores.is_empty() { threads } else { cores.len() },
        threads,
        max_mhz: read(cpu0.join("cpuinfo_max_freq")).and_then(|v| v.parse::<u64>().ok()).map(|k| k / 1000),
        governor: read(cpu0.join("scaling_governor")),
    }
}

#[derive(Serialize)]
pub struct Memory {
    pub total: u64,
    pub available: u64,
    pub swap_total: u64,
    pub swap_free: u64,
}

pub fn memory() -> Memory {
    let info = read("/proc/meminfo").unwrap_or_default();
    let kb = |k: &str| {
        info.lines()
            .find_map(|l| l.strip_prefix(k)?.strip_prefix(':'))
            .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())
            .map_or(0, |v| v * 1024)
    };
    Memory { total: kb("MemTotal"), available: kb("MemAvailable"), swap_total: kb("SwapTotal"), swap_free: kb("SwapFree") }
}

#[derive(Serialize)]
pub struct Disk {
    pub name: String,
    pub model: Option<String>,
    pub size: u64,
    pub kind: &'static str,
}

pub fn disks() -> Vec<Disk> {
    let skip = ["loop", "ram", "zram", "dm-", "sr", "fd"];
    let mut out: Vec<Disk> = fs::read_dir("/sys/block")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if skip.iter().any(|p| name.starts_with(p)) {
                return None;
            }
            let p = e.path();
            let size = read(p.join("size"))?.parse::<u64>().ok()? * 512;
            (size > 0).then(|| Disk {
                kind: if read(p.join("removable")).as_deref() == Some("1") {
                    "Removable"
                } else if name.starts_with("nvme") {
                    "NVMe SSD"
                } else if name.starts_with("mmcblk") {
                    "eMMC / SD"
                } else if read(p.join("queue/rotational")).as_deref() == Some("1") {
                    "Hard drive"
                } else {
                    "SSD"
                },
                model: read(p.join("device/model")),
                name,
                size,
            })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

#[derive(Serialize)]
pub struct Mount {
    pub device: String,
    pub path: String,
    pub fs: String,
    pub total: u64,
    pub free: u64,
    pub readonly: bool,
}

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 3 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 4], 8) {
                out.push(v);
                i += 4;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn mounts() -> Vec<Mount> {
    let mut seen = HashSet::new();
    read("/proc/mounts")
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            let (dev, path, fs, opts) = (f.next()?, unescape(f.next()?), f.next()?, f.next()?);
            let skip = !dev.starts_with("/dev/")
                || dev.starts_with("/dev/loop")
                || matches!(fs, "squashfs" | "iso9660" | "erofs")
                || ["/boot", "/efi", "/snap"].iter().any(|p| path.starts_with(p));
            if skip || !seen.insert(dev.to_string()) {
                return None;
            }
            let (total, free) = space(Path::new(&path))?;
            Some(Mount { device: dev.into(), path, fs: fs.into(), total, free, readonly: opts.split(',').any(|o| o == "ro") })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distro_families() {
        for (id, like, fam, ubuntu) in [
            ("ubuntu", "debian", Family::Debian, true),
            ("linuxmint", "ubuntu debian", Family::Debian, true),
            ("pop", "ubuntu debian", Family::Debian, true),
            ("debian", "", Family::Debian, false),
            ("fedora", "", Family::Fedora, false),
            ("bazzite", "fedora", Family::Fedora, false),
            ("nobara", "fedora", Family::Fedora, false),
            ("arch", "", Family::Arch, false),
            ("cachyos", "arch", Family::Arch, false),
            ("opensuse-tumbleweed", "opensuse suse", Family::Suse, false),
        ] {
            assert_eq!(family(id, like), (fam, ubuntu), "{id}");
        }
    }
}
