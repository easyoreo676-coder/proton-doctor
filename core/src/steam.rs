use crate::{
    system::{home, read, space, writable},
    vdf::Vdf,
};
use serde::Serialize;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

const FLATPAK: &str = ".var/app/com.valvesoftware.Steam";

#[derive(Serialize)]
pub struct Steam {
    pub installs: Vec<Install>,
}

#[derive(Serialize)]
pub struct Install {
    pub kind: &'static str,
    pub root: PathBuf,
    pub client_build: Option<String>,
    pub running: bool,
    pub default_tool: Option<String>,
    pub libraries: Vec<Library>,
    pub proton: Vec<Tool>,
    pub runtimes: Vec<Tool>,
    pub custom_tools: Vec<Tool>,
    pub games: Vec<Game>,
}

#[derive(Serialize)]
pub struct Library {
    pub path: PathBuf,
    pub exists: bool,
    pub writable: bool,
    pub total: u64,
    pub free: u64,
    pub games: usize,
    pub size: u64,
}

#[derive(Serialize, Clone)]
pub struct Tool {
    pub name: String,
    pub internal: Option<String>,
    pub path: PathBuf,
    pub version: Option<String>,
    pub appid: Option<u32>,
}

#[derive(Serialize)]
pub struct Game {
    pub appid: u32,
    pub name: String,
    pub library: PathBuf,
    pub install_dir: PathBuf,
    pub files_present: bool,
    pub size: u64,
    pub state: &'static str,
    pub build: Option<String>,
    pub last_updated: Option<u64>,
    pub last_played: Option<u64>,
    pub playtime_min: Option<u64>,
    pub compat: Compat,
}

#[derive(Serialize, Default)]
pub struct Compat {
    pub forced: Option<String>,
    pub forced_internal: Option<String>,
    pub forced_installed: Option<bool>,
    pub prefix: Option<PathBuf>,
    pub prefix_version: Option<String>,
    pub last_tool: Option<String>,
}

pub fn tool_display(internal: &str) -> String {
    let Some(rest) = internal.strip_prefix("proton_") else {
        return match internal {
            "steamlinuxruntime" => "Steam Linux Runtime".into(),
            s => s.into(),
        };
    };
    match rest {
        "experimental" => "Proton Experimental".into(),
        "hotfix" => "Proton Hotfix".into(),
        r if r.chars().all(|c| c.is_ascii_digit()) && !r.is_empty() => {
            if r.len() == 1 || (r.len() == 2 && r.starts_with('1')) {
                format!("Proton {r}.0")
            } else {
                format!("Proton {}.{}", &r[..1], &r[1..])
            }
        }
        r => format!("Proton {r}"),
    }
}

fn kind_of(root: &Path) -> &'static str {
    let s = root.to_string_lossy();
    if s.contains(FLATPAK) {
        "flatpak"
    } else if s.contains("/snap/steam/") {
        "snap"
    } else {
        "native"
    }
}

pub fn roots() -> Vec<PathBuf> {
    let h = home();
    let mut out: Vec<PathBuf> = Vec::new();
    for c in [
        h.join(".local/share/Steam"),
        h.join(".steam/debian-installation"),
        h.join(".steam/steam"),
        h.join(".steam/root"),
        h.join(FLATPAK).join(".local/share/Steam"),
        h.join(FLATPAK).join("data/Steam"),
        h.join("snap/steam/common/.local/share/Steam"),
    ] {
        if let Ok(p) = c.canonicalize() {
            if (p.join("steamapps").is_dir() || p.join("config/config.vdf").is_file()) && !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

fn pid_alive(pid_file: PathBuf) -> bool {
    read(pid_file).is_some_and(|p| Path::new("/proc").join(p).is_dir())
}

fn custom_tools(root: &Path) -> Vec<Tool> {
    let dirs = [
        root.join("compatibilitytools.d"),
        PathBuf::from("/usr/share/steam/compatibilitytools.d"),
        PathBuf::from("/usr/local/share/steam/compatibilitytools.d"),
    ];
    let mut out: Vec<Tool> = Vec::new();
    for d in dirs.iter().flat_map(|d| fs::read_dir(d).into_iter().flatten().flatten()) {
        let p = d.path();
        let Some(v) = Vdf::load(&p.join("compatibilitytool.vdf")) else { continue };
        for (internal, t) in v.at(&["compatibilitytools", "compat_tools"]).map(Vdf::entries).unwrap_or_default() {
            if out.iter().any(|o| o.internal.as_deref() == Some(internal)) {
                continue;
            }
            out.push(Tool {
                name: t.str("display_name").unwrap_or(internal).into(),
                internal: Some(internal.clone()),
                version: read(p.join("version")).map(|v| v.split_whitespace().last().unwrap_or_default().to_string()),
                path: p.clone(),
                appid: None,
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn last_played(root: &Path) -> HashMap<u32, (u64, u64)> {
    let mut out: HashMap<u32, (u64, u64)> = HashMap::new();
    for u in fs::read_dir(root.join("userdata")).into_iter().flatten().flatten() {
        let Some(v) = Vdf::load(&u.path().join("config/localconfig.vdf")) else { continue };
        let apps = v.at(&["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"]).map(Vdf::entries).unwrap_or_default();
        for (id, a) in apps {
            let (Ok(id), Some(lp)) = (id.parse(), a.str("LastPlayed").and_then(|s| s.parse::<u64>().ok())) else { continue };
            let pt = a.str("Playtime").and_then(|s| s.parse().ok()).unwrap_or(0);
            let e = out.entry(id).or_default();
            if lp > e.0 {
                *e = (lp, pt.max(e.1));
            }
        }
    }
    out
}

fn state(flags: u64) -> &'static str {
    if flags & (512 | 1024) != 0 {
        "updating"
    } else if flags & 4 == 0 {
        "incomplete"
    } else if flags & 2 != 0 {
        "update-pending"
    } else {
        "ready"
    }
}

fn is_tool(name: &str) -> bool {
    name.starts_with("Proton")
        || name.starts_with("Steam Linux Runtime")
        || name.starts_with("Steamworks Common")
        || name == "Legacy Steam Runtime"
}

fn install(root: PathBuf) -> Install {
    let kind = kind_of(&root);
    let lib_vdf = Vdf::load(&root.join("steamapps/libraryfolders.vdf")).or_else(|| Vdf::load(&root.join("config/libraryfolders.vdf")));
    let mut lib_paths = vec![root.clone()];
    for (_, l) in lib_vdf.as_ref().and_then(|v| v.get("libraryfolders")).map(Vdf::entries).unwrap_or_default() {
        if let Some(p) = l.str("path") {
            let p = Path::new(p).canonicalize().unwrap_or_else(|_| p.into());
            if !lib_paths.contains(&p) {
                lib_paths.push(p);
            }
        }
    }
    let mapping = Vdf::load(&root.join("config/config.vdf"));
    let mapping = mapping.as_ref().and_then(|v| v.at(&["InstallConfigStore", "Software", "Valve", "Steam", "CompatToolMapping"]));
    let forced = |id: &str| mapping.and_then(|m| m.get(id)).and_then(|m| m.str("name")).filter(|s| !s.is_empty()).map(String::from);
    let custom = custom_tools(&root);
    let display = |internal: &str| custom.iter().find(|t| t.internal.as_deref() == Some(internal)).map_or_else(|| tool_display(internal), |t| t.name.clone());
    let played = last_played(&root);
    let (mut proton, mut runtimes, mut games, mut libraries) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for lib in lib_paths {
        let apps = lib.join("steamapps");
        let (total, free) = space(&lib).unwrap_or_default();
        let mut entry = Library { exists: apps.is_dir(), writable: writable(&apps), total, free, games: 0, size: 0, path: lib.clone() };
        for f in fs::read_dir(&apps).into_iter().flatten().flatten() {
            let fname = f.file_name().to_string_lossy().into_owned();
            if !fname.starts_with("appmanifest_") || !fname.ends_with(".acf") {
                continue;
            }
            let Some(m) = Vdf::load(&f.path()) else { continue };
            let Some(a) = m.get("AppState") else { continue };
            let (Some(appid), Some(name)) = (a.str("appid").and_then(|s| s.parse::<u32>().ok()), a.str("name")) else { continue };
            let num = |k: &str| a.str(k).and_then(|s| s.parse::<u64>().ok());
            let dir = apps.join("common").join(a.str("installdir").unwrap_or(name));
            let size = num("SizeOnDisk").unwrap_or(0);
            entry.size += size;
            if is_tool(name) {
                let t = Tool { name: name.into(), internal: None, version: read(dir.join("version")).and_then(|v| v.split_whitespace().last().map(String::from)), path: dir, appid: Some(appid) };
                if name.starts_with("Proton") {
                    proton.push(t);
                } else if name.contains("Runtime") {
                    runtimes.push(t);
                }
                continue;
            }
            entry.games += 1;
            let prefix = apps.join("compatdata").join(appid.to_string());
            let info = read(prefix.join("config_info")).unwrap_or_default();
            let mut info = info.lines();
            let prefix_version = info.next().map(String::from).or_else(|| read(prefix.join("version")));
            let last_tool = info.next().and_then(|l| l.split("/files/").next()).and_then(|p| Some(Path::new(p).file_name()?.to_string_lossy().into_owned()));
            let fi = forced(&appid.to_string());
            let custom_forced = fi.as_deref().is_some_and(|i| !i.starts_with("proton_") && !i.starts_with("steamlinuxruntime"));
            games.push(Game {
                appid,
                name: name.into(),
                library: lib.clone(),
                files_present: dir.is_dir(),
                install_dir: dir,
                size,
                state: state(num("StateFlags").unwrap_or(0)),
                build: a.str("buildid").map(String::from),
                last_updated: num("LastUpdated").filter(|&t| t > 0),
                last_played: played.get(&appid).map(|p| p.0),
                playtime_min: played.get(&appid).map(|p| p.1).filter(|&p| p > 0),
                compat: Compat {
                    forced: fi.as_deref().map(display),
                    forced_installed: custom_forced.then(|| custom.iter().any(|t| t.internal == fi)),
                    forced_internal: fi,
                    prefix: prefix.is_dir().then_some(prefix),
                    prefix_version,
                    last_tool,
                },
            });
        }
        libraries.push(entry);
    }
    games.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    proton.sort_by(|a, b| b.name.cmp(&a.name));
    runtimes.sort_by(|a, b| a.name.cmp(&b.name));
    let pid = if kind == "flatpak" { home().join(FLATPAK).join(".steam/steam.pid") } else { home().join(".steam/steam.pid") };
    Install {
        kind,
        client_build: Vdf::load(&root.join("package/steam_client_ubuntu12.manifest")).and_then(|v| v.at(&["ubuntu12", "version"])?.as_str().map(String::from)),
        running: pid_alive(pid),
        default_tool: forced("0").as_deref().map(display),
        libraries,
        proton,
        runtimes,
        custom_tools: custom,
        games,
        root,
    }
}

pub const LAUNCH: [&str; 5] = ["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"];

pub fn user_config(root: &Path) -> Option<PathBuf> {
    let users = Vdf::load(&root.join("config/loginusers.vdf"));
    let recent = users.as_ref().and_then(|u| u.get("users")).and_then(|u| {
        u.entries().iter().find(|(_, v)| v.str("MostRecent") == Some("1")).and_then(|(id, _)| id.parse::<u64>().ok())
    });
    if let Some(id64) = recent {
        let p = root.join("userdata").join((id64.wrapping_sub(76561197960265728) & 0xffff_ffff).to_string()).join("config/localconfig.vdf");
        if p.is_file() {
            return Some(p);
        }
    }
    fs::read_dir(root.join("userdata"))
        .ok()?
        .flatten()
        .map(|e| e.path().join("config/localconfig.vdf"))
        .filter(|p| p.is_file())
        .max_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok())
}

pub fn launch_options(cfg: &Vdf, appid: u32) -> Option<String> {
    cfg.at(&LAUNCH)?.get(&appid.to_string())?.str("LaunchOptions").map(String::from)
}

pub fn detect() -> Steam {
    Steam { installs: roots().into_iter().map(install).collect() }
}

pub fn cover(cache_dirs: &[PathBuf], appid: u32) -> Option<PathBuf> {
    let id = appid.to_string();
    let file = |p: PathBuf| p.is_file().then_some(p);
    cache_dirs.iter().find_map(|c| {
        let d = c.join(&id);
        file(d.join("library_600x900.jpg"))
            .or_else(|| fs::read_dir(&d).ok()?.flatten().find_map(|e| file(e.path().join("library_600x900.jpg"))))
            .or_else(|| file(c.join(format!("{id}_library_600x900.jpg"))))
            .or_else(|| ["library_header.jpg", "header.jpg"].into_iter().find_map(|n| file(d.join(n))))
            .or_else(|| fs::read_dir(&d).ok()?.flatten().find_map(|e| file(e.path().join("library_header.jpg"))))
            .or_else(|| file(c.join(format!("{id}_header.jpg"))))
    })
}

#[cfg(test)]
mod tests {
    use super::tool_display;

    #[test]
    fn tool_names() {
        assert_eq!(tool_display("proton_9"), "Proton 9.0");
        assert_eq!(tool_display("proton_11"), "Proton 11.0");
        assert_eq!(tool_display("proton_513"), "Proton 5.13");
        assert_eq!(tool_display("proton_63"), "Proton 6.3");
        assert_eq!(tool_display("proton_experimental"), "Proton Experimental");
        assert_eq!(tool_display("GE-Proton9-20"), "GE-Proton9-20");
    }
}
