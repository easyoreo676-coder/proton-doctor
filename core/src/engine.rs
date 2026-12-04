use crate::{gpu, system::Family, Snapshot};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Critical,
    Warning,
    Info,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    Confirmed,
    Likely,
    Possible,
    Investigate,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Evidence {
    pub fact: String,
    pub source: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Fix {
    pub title: String,
    #[serde(default)]
    pub steps: Vec<String>,
    #[serde(default)]
    pub commands: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct RepairRef {
    pub kind: String,
    pub appid: u32,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Finding {
    pub rule: String,
    pub area: String,
    pub severity: Severity,
    pub confidence: Confidence,
    pub appid: Option<u32>,
    pub title: String,
    pub explanation: String,
    pub evidence: Vec<Evidence>,
    pub fixes: Vec<Fix>,
    pub repair: Option<RepairRef>,
}

impl Finding {
    pub fn new(severity: Severity, confidence: Confidence, title: impl Into<String>, explanation: impl Into<String>) -> Self {
        Finding {
            rule: String::new(),
            area: String::new(),
            severity,
            confidence,
            appid: None,
            title: title.into(),
            explanation: explanation.into(),
            evidence: vec![],
            fixes: vec![],
            repair: None,
        }
    }
    pub fn ev(mut self, fact: impl Into<String>, source: impl Into<String>) -> Self {
        self.evidence.push(Evidence { fact: fact.into(), source: source.into() });
        self
    }
    pub fn fix(mut self, f: Option<Fix>) -> Self {
        self.fixes.extend(f);
        self
    }
    pub fn game(mut self, appid: u32) -> Self {
        self.appid = Some(appid);
        self
    }
    pub fn repair(mut self, kind: &str, appid: u32) -> Self {
        self.repair = Some(RepairRef { kind: kind.into(), appid });
        self
    }
    pub fn rule(mut self, rule: &str, area: &str) -> Self {
        self.rule = rule.into();
        self.area = area.into();
        self
    }
}

pub fn fix(title: &str, steps: &[&str]) -> Option<Fix> {
    Some(Fix { title: title.into(), steps: steps.iter().map(|s| s.to_string()).collect(), commands: vec![] })
}

pub struct Pkgs {
    pub arch: String,
    pub deb: String,
    pub fedora: String,
    pub suse: Option<String>,
    pub generic: &'static str,
}

pub fn packages(f: Family, p: &Pkgs, multiarch: bool) -> Option<Fix> {
    let cmd = |title: &str, step: &str, commands: Vec<String>| Some(Fix { title: title.into(), steps: vec![step.into()], commands });
    let rpmfusion = p.fedora.contains("xorg-x11-drv-nvidia");
    match f {
        Family::Arch => cmd(
            "Install the packages with pacman",
            if multiarch { "32-bit packages come from the multilib repository. Make sure [multilib] is enabled in /etc/pacman.conf, then restart Steam." } else { "Run this in a terminal, then restart Steam." },
            vec![format!("sudo pacman -S --needed {}", p.arch)],
        ),
        Family::Debian => cmd(
            "Install the packages with apt",
            "Run these in a terminal, then restart Steam.",
            [multiarch.then(|| "sudo dpkg --add-architecture i386 && sudo apt update".to_string()), Some(format!("sudo apt install {}", p.deb))].into_iter().flatten().collect(),
        ),
        Family::Fedora => cmd(
            "Install the packages with dnf",
            if rpmfusion { "Fedora gets the NVIDIA driver from RPM Fusion. With RPM Fusion's nonfree repository enabled, run this in a terminal, then restart Steam." } else { "Run this in a terminal, then restart Steam." },
            vec![format!("sudo dnf install {}", p.fedora)],
        ),
        Family::Suse => match &p.suse {
            Some(s) => cmd("Install the packages with zypper", "Run this in a terminal, then restart Steam.", vec![format!("sudo zypper install {s}")]),
            None => fix("Install the packages", &[p.generic]),
        },
        Family::Other => fix("Install the packages", &[p.generic]),
    }
}

pub fn driver_pkgs(s: &Snapshot, bits32: bool) -> Pkgs {
    let drivers: Vec<&str> = s.gpus.iter().filter_map(|g| g.driver.as_deref()).collect();
    let v = if drivers.contains(&"nvidia") {
        0
    } else if drivers.iter().any(|d| *d == "amdgpu" || *d == "radeon") {
        1
    } else if drivers.iter().any(|d| *d == "i915" || *d == "xe") {
        2
    } else {
        3
    };
    let pick = |o: [&str; 4]| o[v].to_string();
    let major = s.gpus.iter().find(|g| g.driver.as_deref() == Some("nvidia")).and_then(|g| g.userspace_version.as_deref().or(g.driver_version.as_deref())).and_then(|v| v.split('.').next()).filter(|m| m.parse::<u32>().is_ok());
    let nv_deb = |arch: &str| match major {
        Some(m) if s.os.ubuntu => format!("libnvidia-gl-{m}{arch} libvulkan1{arch}"),
        _ if s.os.ubuntu => format!("libvulkan1{arch}"),
        _ => format!("nvidia-driver-libs{arch} libvulkan1{arch}"),
    };
    if bits32 {
        Pkgs {
            arch: pick(["lib32-nvidia-utils lib32-vulkan-icd-loader", "lib32-vulkan-radeon lib32-vulkan-icd-loader", "lib32-vulkan-intel lib32-vulkan-icd-loader", "lib32-mesa lib32-vulkan-icd-loader"]),
            deb: if v == 0 { nv_deb(":i386") } else { pick(["", "mesa-vulkan-drivers:i386 libvulkan1:i386", "mesa-vulkan-drivers:i386 libvulkan1:i386", "mesa-vulkan-drivers:i386 libvulkan1:i386"]) },
            fedora: pick(["xorg-x11-drv-nvidia-libs.i686 vulkan-loader.i686", "mesa-vulkan-drivers.i686 vulkan-loader.i686", "mesa-vulkan-drivers.i686 vulkan-loader.i686", "mesa-vulkan-drivers.i686 vulkan-loader.i686"]),
            suse: [None, Some("libvulkan_radeon-32bit libvulkan1-32bit"), Some("libvulkan_intel-32bit libvulkan1-32bit"), None][v].map(String::from),
            generic: "Install the 32-bit Vulkan loader and the 32-bit Vulkan driver for your graphics card from your distribution's packages, then restart Steam.",
        }
    } else {
        Pkgs {
            arch: pick(["nvidia-utils vulkan-icd-loader", "vulkan-radeon vulkan-icd-loader", "vulkan-intel vulkan-icd-loader", "mesa vulkan-icd-loader"]),
            deb: if v == 0 { nv_deb("") } else { pick(["", "mesa-vulkan-drivers libvulkan1", "mesa-vulkan-drivers libvulkan1", "mesa-vulkan-drivers libvulkan1"]) },
            fedora: pick(["xorg-x11-drv-nvidia vulkan-loader", "mesa-vulkan-drivers vulkan-loader", "mesa-vulkan-drivers vulkan-loader", "mesa-vulkan-drivers vulkan-loader"]),
            suse: [None, Some("libvulkan_radeon libvulkan1"), Some("libvulkan_intel libvulkan1"), None][v].map(String::from),
            generic: "Install the Vulkan loader (libvulkan) and the Vulkan driver for your graphics card from your distribution's packages, then restart Steam.",
        }
    }
}

pub fn gib(b: u64) -> String {
    format!("{:.1} GB", b as f64 / 1e9)
}

const PROBE: &str = "Vulkan device check";
use Confidence::*;
use Severity::*;

fn vulkan_missing(s: &Snapshot) -> Vec<Finding> {
    let p = &s.vulkan.probe;
    if p.status != "no-loader" {
        return vec![];
    }
    vec![Finding::new(Critical, Confirmed, "Vulkan is not installed", "Proton translates DirectX into Vulkan, so almost every Windows game needs it. Without the Vulkan loader those games cannot start.")
        .ev("libvulkan.so.1 could not be loaded", PROBE)
        .ev(p.detail.clone().unwrap_or_default(), PROBE)
        .fix(packages(s.os.family, &driver_pkgs(s, false), false))]
}

fn vulkan_broken(s: &Snapshot) -> Vec<Finding> {
    let p = &s.vulkan.probe;
    let title = match p.status.as_str() {
        "crashed" => "Your graphics driver crashed while starting Vulkan",
        "timeout" => "Vulkan hangs while starting",
        "error" => "Vulkan fails to start",
        _ => return vec![],
    };
    let mut f = Finding::new(Critical, Likely, title, "Proton Doctor tried to start Vulkan the same way a game would, and it failed. Games that use Proton or Vulkan will most likely fail in the same place, often as an instant crash or a black screen.")
        .ev(p.detail.clone().unwrap_or_else(|| p.status.clone()), PROBE);
    if let Some(l) = &s.vulkan.loader64 {
        f = f.ev(format!("Vulkan loader found at {l}"), "Library search");
    }
    vec![f.fix(fix("Restart after driver updates", &["If your graphics driver was updated recently, restart your computer so the new driver is fully loaded.", "If it still fails, reinstall your graphics driver packages."]))]
}

fn vulkan_no_devices(s: &Snapshot) -> Vec<Finding> {
    let p = &s.vulkan.probe;
    if p.status != "ok" || !p.devices.is_empty() {
        return vec![];
    }
    let mut f = Finding::new(Critical, Confirmed, "Vulkan cannot see your graphics card", "Vulkan itself is installed, but no driver offered a device to it. That usually means the Vulkan driver for your GPU vendor is missing.")
        .ev("Vulkan started but listed 0 devices", PROBE)
        .ev(format!("{} Vulkan driver manifest(s) installed", s.vulkan.icds.len()), "/usr/share/vulkan/icd.d");
    for g in &s.gpus {
        f = f.ev(format!("{} {} uses kernel driver {}", g.vendor, g.name, g.driver.as_deref().unwrap_or("none")), "/sys/bus/pci");
    }
    vec![f.fix(packages(s.os.family, &driver_pkgs(s, false), false))]
}

fn vulkan_software(s: &Snapshot) -> Vec<Finding> {
    let p = &s.vulkan.probe;
    if p.devices.is_empty() || !p.devices.iter().all(|d| d.kind == "cpu") {
        return vec![];
    }
    vec![Finding::new(Critical, Confirmed, "Games would render on your CPU", "The only Vulkan device available is a software renderer. Games will be extremely slow or refuse to start, because the real GPU driver is not being used.")
        .ev(format!("Only Vulkan device: {}", p.devices[0].name), PROBE)
        .fix(packages(s.os.family, &driver_pkgs(s, false), false))]
}

fn gpu_without_vulkan(s: &Snapshot) -> Vec<Finding> {
    let p = &s.vulkan.probe;
    if p.status != "ok" || p.devices.is_empty() {
        return vec![];
    }
    s.gpus
        .iter()
        .filter(|g| !p.devices.iter().any(|d| d.vendor_id == g.vendor_id && d.device_id == g.device_id))
        .filter(|g| g.driver.as_deref() != Some("vfio-pci"))
        .map(|g| {
            Finding::new(Warning, Likely, format!("{} has no Vulkan driver", g.name), "This graphics card is in your system, but Vulkan cannot use it. Games will run on a different GPU, which may be slower.")
                .ev(format!("{} {} found at PCI {}", g.vendor, g.name, g.slot), "/sys/bus/pci")
                .ev(format!("Vulkan devices: {}", p.devices.iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join(", ")), PROBE)
        })
        .collect()
}

fn vulkan_32bit(s: &Snapshot) -> Vec<Finding> {
    let native = s.steam.installs.iter().any(|i| i.kind == "native");
    if !native || s.vulkan.loader64.is_none() {
        return vec![];
    }
    let pk = driver_pkgs(s, true);
    if s.vulkan.loader32.is_none() {
        return vec![Finding::new(Warning, Confirmed, "32-bit Vulkan is missing", "Many older Windows games are 32-bit. Under Proton they need the 32-bit Vulkan loader and driver, otherwise they crash on launch or show a black screen. Steam itself also expects 32-bit graphics libraries.")
            .ev("No 32-bit libvulkan.so.1 found", "/usr/lib32, /usr/lib/i386-linux-gnu, /usr/lib")
            .ev("Native Steam is installed", "Steam detection")
            .fix(packages(s.os.family, &pk, true))];
    }
    s.gpus
        .iter()
        .filter(|g| g.primary || s.gpus.len() == 1)
        .filter_map(|g| {
            let drv = g.driver.as_deref()?;
            (!gpu::has_32bit_driver(drv, &s.vulkan)?).then(|| {
                Finding::new(Warning, Likely, format!("32-bit Vulkan driver for {} is missing", g.vendor), "The 32-bit Vulkan loader is installed, but there is no 32-bit Vulkan driver for your graphics card. 32-bit Windows games under Proton will not find your GPU.")
                    .ev(format!("{} uses kernel driver {drv}", g.name), "/sys/bus/pci")
                    .ev(format!("No 32-bit library behind the {drv} Vulkan driver manifest"), "Vulkan driver manifests")
                    .fix(packages(s.os.family, &pk, true))
            })
        })
        .collect()
}

fn rebuild_module(f: Family) -> Option<Fix> {
    let (step, cmds): (&str, &[&str]) = match f {
        Family::Fedora => ("akmods builds the module in the background after a kernel or driver update. If a restart did not help, build it now, then restart again.", &["sudo akmods --force", "sudo dracut --force"]),
        Family::Debian => ("DKMS builds the module after a kernel or driver update. If a restart did not help, build it now, then restart again.", &["sudo dkms autoinstall"]),
        Family::Arch => ("If a restart did not help, the kernel and the driver package may be out of step. Update the whole system, then restart again.", &["sudo pacman -Syu"]),
        _ => ("If a restart did not help, reinstall the NVIDIA driver and its kernel module package, then restart again.", &[]),
    };
    Some(Fix { title: "If the versions still differ".into(), steps: vec![step.into()], commands: cmds.iter().map(|c| c.to_string()).collect() })
}

fn nvidia_install(os: &crate::system::Os) -> Option<Fix> {
    let (step, cmds): (&str, &[&str]) = match os.family {
        Family::Debian if os.ubuntu => ("Ubuntu picks the recommended NVIDIA driver for your card. Run this, then restart.", &["sudo ubuntu-drivers install"]),
        Family::Fedora => ("Fedora gets the NVIDIA driver from RPM Fusion. With RPM Fusion's nonfree repository enabled, run this, wait a few minutes for the module to build, then restart.", &["sudo dnf install akmod-nvidia xorg-x11-drv-nvidia-cuda"]),
        Family::Debian => ("Debian ships the NVIDIA driver in its non-free repository. Enable contrib, non-free and non-free-firmware, run this, then restart.", &["sudo apt install nvidia-driver firmware-misc-nonfree"]),
        Family::Arch => ("Install the driver that matches your card from the Arch Wiki's NVIDIA page, then restart. GTX 16 series and newer use nvidia-open.", &[]),
        _ => ("Your distribution's documentation explains how to install the NVIDIA driver. Newer cards can also use the NVK Vulkan driver with nouveau.", &[]),
    };
    Some(Fix { title: "Consider NVIDIA's driver".into(), steps: vec![step.into()], commands: cmds.iter().map(|c| c.to_string()).collect() })
}

fn nvidia_mismatch(s: &Snapshot) -> Vec<Finding> {
    let norm = |v: &str| v.split('.').map(|p| p.trim().parse::<u32>().unwrap_or(u32::MAX)).collect::<Vec<_>>();
    s.gpus
        .iter()
        .filter(|g| g.driver.as_deref() == Some("nvidia"))
        .filter_map(|g| {
            let (k, u) = (g.driver_version.as_deref()?, g.userspace_version.as_deref()?);
            (norm(k) != norm(u)).then(|| {
                Finding::new(Critical, Confirmed, "NVIDIA driver is half updated", "The NVIDIA kernel module that is running is a different version from the NVIDIA libraries on disk. This happens after a driver update without a restart, and it breaks Vulkan and OpenGL for games.")
                    .ev(format!("Running kernel module: {k}"), "/sys/module/nvidia/version")
                    .ev(format!("Installed driver libraries: {u}"), "Vulkan driver / libnvidia-glcore")
                    .fix(fix("Restart your computer", &["Restart so the kernel module matches the installed driver."]))
                    .fix(rebuild_module(s.os.family))
            })
        })
        .collect()
}

fn nouveau(s: &Snapshot) -> Vec<Finding> {
    s.gpus
        .iter()
        .filter(|g| g.driver.as_deref() == Some("nouveau"))
        .map(|g| {
            Finding::new(Info, Possible, "NVIDIA card is using the open-source nouveau driver", "Nouveau works, but on many NVIDIA cards games run noticeably slower than with NVIDIA's own driver, and some features games rely on may be missing.")
                .ev(format!("{} uses kernel driver nouveau", g.name), "/sys/bus/pci")
                .fix(nvidia_install(&s.os))
        })
        .collect()
}

fn steam_missing(s: &Snapshot) -> Vec<Finding> {
    if !s.steam.installs.is_empty() {
        return vec![];
    }
    vec![Finding::new(Warning, Confirmed, "Steam was not found", "Proton Doctor looked for native, Flatpak and Snap installs of Steam in your home folder and found none, so it cannot list your games.")
        .ev("No Steam folder with a steamapps directory", "~/.local/share/Steam, ~/.steam, ~/.var/app/com.valvesoftware.Steam, ~/snap/steam")
        .fix(fix("Install Steam, or start it once", &["If Steam is installed, launch it once and log in so it creates its folders, then rescan."]))]
}

fn steam_multiple(s: &Snapshot) -> Vec<Finding> {
    if s.steam.installs.len() < 2 {
        return vec![];
    }
    let mut f = Finding::new(Info, Possible, "More than one Steam install", "Each Steam install has its own games, Proton versions and settings. If a fix seems to do nothing, check that you are launching the same Steam you changed.");
    for i in &s.steam.installs {
        f = f.ev(format!("{} Steam at {}", i.kind, i.root.display()), "Steam detection");
    }
    vec![f]
}

fn libraries(s: &Snapshot) -> Vec<Finding> {
    let mut out = vec![];
    for l in s.steam.installs.iter().flat_map(|i| &i.libraries) {
        let p = l.path.display();
        if !l.exists {
            out.push(
                Finding::new(Warning, Confirmed, "A Steam library folder is missing", "Steam has a library registered at a location that does not exist right now. Games stored there will show as not installed. This is common when a drive is not mounted.")
                    .ev(format!("{p}/steamapps does not exist"), "libraryfolders.vdf")
                    .fix(fix("Mount the drive or remove the library", &["If the library is on another drive, make sure that drive is mounted before starting Steam.", "If you no longer use it, remove it in Steam > Settings > Storage."])),
            );
        } else if !l.writable {
            out.push(
                Finding::new(Critical, Confirmed, "Steam cannot write to a library folder", "Your user account cannot write to this library. Steam will fail to update or install games there, and games that save inside their folder can break.")
                    .ev(format!("{p}/steamapps is not writable by your user"), "File permission check")
                    .fix(Some(Fix {
                        title: "Take ownership of the folder".into(),
                        steps: vec!["Make your user the owner of the library folder. Check the path before running this.".into()],
                        commands: vec![format!("sudo chown -R \"$USER\": \"{p}/steamapps\"")],
                    })),
            );
        } else if l.total > 0 && (l.free < 10_000_000_000 || l.free * 20 < l.total) {
            out.push(
                Finding::new(Warning, Confirmed, "Steam library is almost full", "Game updates, shader caches and Proton prefixes all need free space. When a drive fills up, updates fail and games can crash or refuse to start.")
                    .ev(format!("{} free of {} at {p}", gib(l.free), gib(l.total)), "Filesystem usage")
                    .fix(fix("Free up space", &["Uninstall games you are not playing, or move some to another library in Steam > Settings > Storage."])),
            );
        }
    }
    out
}

fn game_files(s: &Snapshot) -> Vec<Finding> {
    s.steam
        .installs
        .iter()
        .flat_map(|i| &i.games)
        .filter(|g| !g.files_present && g.state != "incomplete")
        .map(|g| {
            Finding::new(Warning, Confirmed, format!("{} is missing its game files", g.name), "Steam lists this game as installed, but its install folder does not exist. Launching it will fail until the files are restored.")
                .game(g.appid)
                .ev(format!("{} does not exist", g.install_dir.display()), format!("appmanifest_{}.acf", g.appid))
                .fix(fix("Verify the game files", &["In Steam, right-click the game > Properties > Installed Files > Verify integrity of game files."]))
        })
        .collect()
}

fn compat_tool(s: &Snapshot) -> Vec<Finding> {
    s.steam
        .installs
        .iter()
        .flat_map(|i| &i.games)
        .filter(|g| g.compat.forced_installed == Some(false))
        .map(|g| {
            let t = g.compat.forced.clone().unwrap_or_default();
            Finding::new(Critical, Confirmed, format!("{} is set to a compatibility tool that is not installed", g.name), "This game is forced to run with a specific Proton build, but that build is no longer installed. Steam usually refuses to launch the game, or silently does nothing.")
                .game(g.appid)
                .ev(format!("Forced tool: {t}"), "config/config.vdf CompatToolMapping")
                .ev("No compatibilitytools.d folder provides it", "compatibilitytools.d")
                .fix(fix("Pick an installed Proton version", &["In Steam, right-click the game > Properties > Compatibility, and choose an installed Proton version.", "Or reinstall the custom Proton build into compatibilitytools.d."]))
                .repair("compat-clear", g.appid)
        })
        .collect()
}

fn game_state(s: &Snapshot) -> Vec<Finding> {
    s.steam
        .installs
        .iter()
        .flat_map(|i| &i.games)
        .filter(|g| g.files_present && matches!(g.state, "update-pending" | "incomplete"))
        .map(|g| {
            let (sev, title, text) = if g.state == "incomplete" {
                (Warning, format!("{} did not finish downloading", g.name), "Steam marks this game as not fully installed. It cannot be launched until the download or update completes.")
            } else {
                (Info, format!("{} has an update waiting", g.name), "Steam will usually install the update before it lets you play. If the game will not start, check the Downloads page in Steam.")
            };
            Finding::new(sev, Confirmed, title, text)
                .game(g.appid)
                .ev(format!("Install state: {}", g.state), format!("appmanifest_{}.acf StateFlags", g.appid))
                .fix(fix("Let Steam finish", &["Open Steam > Downloads and let the update or download finish, then try again."]))
        })
        .collect()
}

pub struct Rule {
    pub id: &'static str,
    pub area: &'static str,
    pub run: fn(&Snapshot) -> Vec<Finding>,
}

fn steam_devices(s: &Snapshot) -> Option<Fix> {
    packages(s.os.family, &Pkgs { arch: "steam-devices".into(), deb: "steam-devices".into(), fedora: "steam-devices".into(), suse: None, generic: "Install your distribution's steam-devices package (Steam's udev rules for controllers), then unplug and reconnect the controller." }, false).map(|mut f| {
        f.steps = vec!["Steam's udev rules give your user access to controllers. Run this, then unplug and reconnect the controller.".into()];
        if s.os.family == Family::Arch {
            f.steps.push("steam-devices is in the multilib repository.".into());
        }
        f
    })
}

fn controller_access(s: &Snapshot) -> Vec<Finding> {
    if s.steam.installs.is_empty() {
        return vec![];
    }
    s.controllers
        .devices
        .iter()
        .filter(|d| !d.hidraw_ok && crate::controllers::STEAM_INPUT.contains(&d.vendor_id))
        .map(|d| {
            let mut f = Finding::new(Warning, Likely, format!("Steam cannot talk to {} directly", d.name), "Steam Input reads controllers like this one through their raw HID device. Your user is not allowed to open it, so Steam may not see the controller, or buttons, gyro, rumble and lights may not work.")
                .ev(format!("{} is not readable and writable by your user", d.hidraw.join(", ")), "Device permissions");
            f = if s.controllers.rules.is_empty() { f.ev("No Steam controller udev rules found", "/usr/lib/udev/rules.d, /etc/udev/rules.d") } else { f.ev(format!("Rules installed: {}", s.controllers.rules.join(", ")), "udev rules") };
            f.fix(steam_devices(s))
        })
        .collect()
}

fn controller_uinput(s: &Snapshot) -> Vec<Finding> {
    if s.steam.installs.is_empty() {
        return vec![];
    }
    match s.controllers.uinput {
        Some(false) => vec![Finding::new(Warning, Confirmed, "Steam cannot create virtual controllers", "Steam Input turns every controller into a virtual Xbox controller through /dev/uinput. Your user cannot write to it, so games may not see any controller while Steam Input is on.")
            .ev("/dev/uinput is not writable by your user", "Device permissions")
            .fix(steam_devices(s))],
        None => vec![Finding::new(Info, Possible, "The uinput module is not loaded", "Steam Input needs /dev/uinput to create virtual controllers. It is usually loaded on demand, so this only matters if controllers do not work in games.")
            .ev("/dev/uinput does not exist", "/dev")
            .fix(Some(Fix { title: "Load the module".into(), steps: vec!["Load it now. To load it at every boot, add uinput to a file in /etc/modules-load.d/.".into()], commands: vec!["sudo modprobe uinput".into()] }))],
        _ => vec![],
    }
}

fn controller_xbox(s: &Snapshot) -> Vec<Finding> {
    let c = &s.controllers;
    let mut out = vec![];
    if c.xbox_adapter && !c.modules.iter().any(|m| m.starts_with("xone")) {
        out.push(Finding::new(Warning, Likely, "The Xbox Wireless Adapter has no driver", "Microsoft's USB wireless adapter needs the xone driver on Linux. Without it, controllers paired to the adapter do not connect.")
            .ev("Xbox Wireless Adapter found on USB", "/sys/class/hidraw")
            .ev("The xone kernel modules are not loaded", "/sys/module")
            .fix(fix("Install xone", &["Install the xone driver (packaged as xone-dkms or similar on most distributions, or from github.com/dlundqvist/xone), then reconnect the adapter."])));
    }
    if c.devices.iter().any(|d| d.vendor_id == 0x045e && d.bus == "Bluetooth") && !c.modules.iter().any(|m| m.contains("xpadneo")) {
        out.push(Finding::new(Info, Possible, "Xbox controller over Bluetooth without xpadneo", "Xbox controllers work over Bluetooth with the standard driver, but rumble, battery level and some button layouts are better with the xpadneo driver.")
            .ev("An Xbox controller is connected over Bluetooth", "/sys/class/hidraw")
            .ev("xpadneo is not loaded", "/sys/module")
            .fix(fix("Consider xpadneo", &["Install xpadneo from your distribution or from github.com/atar-axis/xpadneo, then reconnect the controller."])));
    }
    out
}

pub const RULES: &[Rule] = &[
    Rule { id: "vulkan.not-installed", area: "graphics", run: vulkan_missing },
    Rule { id: "vulkan.init-failed", area: "graphics", run: vulkan_broken },
    Rule { id: "vulkan.no-devices", area: "graphics", run: vulkan_no_devices },
    Rule { id: "vulkan.software-only", area: "graphics", run: vulkan_software },
    Rule { id: "vulkan.gpu-unused", area: "graphics", run: gpu_without_vulkan },
    Rule { id: "vulkan.no-32bit", area: "graphics", run: vulkan_32bit },
    Rule { id: "nvidia.version-mismatch", area: "graphics", run: nvidia_mismatch },
    Rule { id: "gpu.nouveau", area: "graphics", run: nouveau },
    Rule { id: "steam.not-found", area: "steam", run: steam_missing },
    Rule { id: "steam.multiple-installs", area: "steam", run: steam_multiple },
    Rule { id: "library.health", area: "storage", run: libraries },
    Rule { id: "game.files-missing", area: "game", run: game_files },
    Rule { id: "game.compat-tool-missing", area: "game", run: compat_tool },
    Rule { id: "game.install-state", area: "game", run: game_state },
    Rule { id: "controller.access", area: "steam", run: controller_access },
    Rule { id: "controller.uinput", area: "steam", run: controller_uinput },
    Rule { id: "controller.xbox", area: "steam", run: controller_xbox },
];

pub fn sort(f: &mut [Finding]) {
    f.sort_by_key(|f| (f.severity, f.confidence as u8));
}

pub fn evaluate(s: &Snapshot) -> Vec<Finding> {
    let mut out: Vec<Finding> = RULES.iter().flat_map(|r| (r.run)(s).into_iter().map(|f| f.rule(r.id, r.area))).collect();
    sort(&mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pk() -> Pkgs {
        Pkgs { arch: "a".into(), deb: "libnvidia-gl-580:i386".into(), fedora: "xorg-x11-drv-nvidia-libs.i686".into(), suse: None, generic: "g" }
    }

    #[test]
    fn distro_commands() {
        let deb = packages(Family::Debian, &pk(), true).unwrap();
        assert_eq!(deb.commands, ["sudo dpkg --add-architecture i386 && sudo apt update", "sudo apt install libnvidia-gl-580:i386"]);
        let fed = packages(Family::Fedora, &pk(), true).unwrap();
        assert_eq!(fed.commands, ["sudo dnf install xorg-x11-drv-nvidia-libs.i686"]);
        assert!(fed.steps[0].contains("RPM Fusion"));
        assert_eq!(rebuild_module(Family::Fedora).unwrap().commands[0], "sudo akmods --force");
        assert!(packages(Family::Other, &pk(), true).unwrap().commands.is_empty());
    }
}
