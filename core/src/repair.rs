use crate::{
    steam::{self, Install, LAUNCH},
    store,
    vdf::Vdf,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

const MAPPING: [&str; 5] = ["InstallConfigStore", "Software", "Valve", "Steam", "CompatToolMapping"];

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Change {
    pub target: String,
    pub action: String,
    pub before: String,
    pub after: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Plan {
    pub kind: String,
    pub appid: u32,
    pub game: String,
    pub title: String,
    pub summary: String,
    pub changes: Vec<Change>,
    pub notes: Vec<String>,
    pub blocked: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Undo {
    LaunchOptions { file: String, appid: u32, previous: Option<String>, applied: String },
    Move { backup: String, original: String },
    CompatTool { file: String, appid: u32, entry: Vec<(String, String)> },
    Overlay { file: String, appid: u32, previous: Option<String> },
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Record {
    pub id: String,
    pub at: u64,
    pub plan: Plan,
    pub verified: bool,
    pub backup: Option<String>,
    pub undo: Undo,
    pub undone_at: Option<u64>,
}

pub const KINDS: &[(&str, &str)] = &[
    ("proton-log-on", "Turn on Proton logging"),
    ("proton-log-off", "Turn off Proton logging"),
    ("mangohud-on", "Record performance with MangoHud"),
    ("mangohud-off", "Stop recording performance with MangoHud"),
    ("shader-reset", "Reset the shader cache"),
    ("prefix-reset", "Reset the Proton prefix"),
    ("compat-clear", "Stop forcing a compatibility tool"),
];

pub enum Edit {
    Env(&'static [&'static str]),
    Wrap(&'static [&'static str]),
    Overlay,
}

pub struct Opt {
    pub id: &'static str,
    pub on: &'static str,
    pub off: &'static str,
    pub summary: &'static str,
    pub edit: Edit,
    pub needs: Option<&'static str>,
}

pub const OPTIONS: &[Opt] = &[
    Opt { id: "wined3d", on: "Use the older OpenGL renderer (WineD3D)", off: "Go back to Vulkan rendering (DXVK)", summary: "Proton normally turns DirectX into Vulkan. PROTON_USE_WINED3D=1 uses Wine's older OpenGL path instead. It is slower, but works around some Vulkan driver crashes and black screens.", edit: Edit::Env(&["PROTON_USE_WINED3D=1"]), needs: None },
    Opt { id: "nvapi", on: "Turn on DLSS and NVIDIA features", off: "Turn off NVIDIA features", summary: "PROTON_ENABLE_NVAPI=1 lets the game see NVIDIA's NVAPI, which DLSS, Reflex and some games' NVIDIA paths need. Only useful on NVIDIA cards.", edit: Edit::Env(&["PROTON_ENABLE_NVAPI=1"]), needs: None },
    Opt { id: "nosync", on: "Turn off esync and fsync", off: "Turn esync and fsync back on", summary: "PROTON_NO_ESYNC=1 and PROTON_NO_FSYNC=1 make Proton use slower but simpler thread syncing. Try it when a game freezes or crashes at random and nothing else explains it.", edit: Edit::Env(&["PROTON_NO_ESYNC=1", "PROTON_NO_FSYNC=1"]), needs: None },
    Opt { id: "wayland", on: "Use Proton's native Wayland mode", off: "Stop using Proton's Wayland mode", summary: "PROTON_ENABLE_WAYLAND=1 draws the game straight to Wayland instead of through XWayland. Needs Proton 10 or newer and a Wayland session. It can fix scaling and multi-monitor problems, and can cause new ones.", edit: Edit::Env(&["PROTON_ENABLE_WAYLAND=1"]), needs: None },
    Opt { id: "gamemode", on: "Run with GameMode", off: "Stop running with GameMode", summary: "Starts the game through gamemoderun, which asks the system for full CPU speed and higher priority while the game runs.", edit: Edit::Wrap(&["gamemoderun"]), needs: Some("gamemoderun") },
    Opt { id: "gamescope", on: "Run inside gamescope", off: "Stop running inside gamescope", summary: "Starts the game fullscreen inside gamescope, Valve's small game compositor. It fixes many resolution, scaling and window-focus problems.", edit: Edit::Wrap(&["gamescope", "-f", "--"]), needs: Some("gamescope") },
    Opt { id: "overlay", on: "Turn off the Steam overlay", off: "Turn the Steam overlay back on", summary: "The Steam overlay hooks into the game's rendering. Turning it off for this game fixes some crashes at launch, stutter and black screens.", edit: Edit::Overlay, needs: None },
];

#[derive(Serialize)]
pub struct OptState {
    pub id: &'static str,
    pub label: &'static str,
    pub summary: &'static str,
    pub on: bool,
    pub missing: Option<&'static str>,
}

const APPS: [&str; 2] = ["UserLocalConfigStore", "Apps"];

fn overlay_value(v: &Vdf, appid: u32) -> Option<String> {
    v.at(&APPS)?.get(&appid.to_string())?.str("OverlayAppEnable").map(String::from)
}

fn opt_on(o: &Opt, launch: &str, cfg: Option<&Vdf>, appid: u32) -> bool {
    match o.edit {
        Edit::Env(vars) => vars.iter().all(|v| launch.split_whitespace().any(|t| t == *v)),
        Edit::Wrap(tokens) => has_wrap(launch, tokens),
        Edit::Overlay => cfg.and_then(|c| overlay_value(c, appid)).as_deref() == Some("0"),
    }
}

pub fn options(appid: u32) -> Result<Vec<OptState>, String> {
    let (inst, _) = find(appid)?;
    let cfg = steam::user_config(&inst.root).and_then(|f| Vdf::load(&f));
    let launch = cfg.as_ref().and_then(|c| steam::launch_options(c, appid)).unwrap_or_default();
    Ok(OPTIONS
        .iter()
        .map(|o| {
            let on = opt_on(o, &launch, cfg.as_ref(), appid);
            OptState { id: o.id, label: if on { o.off } else { o.on }, summary: o.summary, on, missing: o.needs.filter(|b| crate::cmd::which(b).is_none()) }
        })
        .collect())
}

fn has_wrap(opts: &str, tokens: &[&str]) -> bool {
    let t: Vec<&str> = opts.split_whitespace().collect();
    t.windows(tokens.len()).any(|w| w == tokens)
}

pub fn add_wrap(opts: &str, tokens: &[&str]) -> String {
    if has_wrap(opts, tokens) {
        return opts.trim().to_string();
    }
    let o = add_env(opts, &[]);
    o.replacen("%command%", &format!("{} %command%", tokens.join(" ")), 1)
}

pub fn remove_wrap(opts: &str, tokens: &[&str]) -> String {
    let mut t: Vec<&str> = opts.split_whitespace().collect();
    if let Some(i) = t.windows(tokens.len()).position(|w| w == tokens) {
        t.drain(i..i + tokens.len());
    }
    let s = t.join(" ");
    if s == "%command%" {
        String::new()
    } else {
        s
    }
}

fn option(kind: &str) -> Option<(&'static Opt, bool)> {
    let (state, id) = kind.split_once(':')?;
    let o = OPTIONS.iter().find(|o| o.id == id)?;
    match state {
        "opt-on" => Some((o, true)),
        "opt-off" => Some((o, false)),
        _ => None,
    }
}

fn launch_kind(kind: &str) -> bool {
    matches!(kind, "proton-log-on" | "proton-log-off" | "mangohud-on" | "mangohud-off") || option(kind).is_some_and(|(o, _)| !matches!(o.edit, Edit::Overlay))
}

pub fn mangohud_dir() -> PathBuf {
    store::dir().join("mangohud")
}

fn find(appid: u32) -> Result<(Install, steam::Game), String> {
    for mut i in steam::detect().installs {
        if let Some(pos) = i.games.iter().position(|g| g.appid == appid) {
            let g = i.games.remove(pos);
            return Ok((i, g));
        }
    }
    Err("This game is not installed in any Steam library Proton Doctor can see.".into())
}

fn steam_running() -> bool {
    steam::detect().installs.iter().any(|i| i.running)
}

const CLOSE_STEAM: &str = "Steam is running. Steam rewrites its settings when it exits, so close Steam completely (Steam > Exit), then review this change again.";

pub fn add_env(opts: &str, vars: &[String]) -> String {
    let mut o = opts.trim().to_string();
    if o.is_empty() {
        o = "%command%".into();
    } else if !o.contains("%command%") {
        o = format!("%command% {o}");
    }
    let missing: Vec<&str> = vars.iter().map(String::as_str).filter(|v| !o.split_whitespace().any(|t| t == *v)).collect();
    if missing.is_empty() {
        o
    } else {
        format!("{} {o}", missing.join(" "))
    }
}

pub fn remove_env(opts: &str, keys: &[&str]) -> String {
    let kept: Vec<&str> = opts.split_whitespace().filter(|t| !keys.iter().any(|k| t.split_once('=').map_or(*t == *k, |(a, _)| a == *k))).collect();
    let s = kept.join(" ");
    if s == "%command%" {
        String::new()
    } else {
        s
    }
}

fn show(s: &str) -> String {
    if s.trim().is_empty() {
        "(none)".into()
    } else {
        s.into()
    }
}

fn stamp() -> String {
    format!("pd-backup-{}", store::now())
}

pub fn plan(kind: &str, appid: u32) -> Result<Plan, String> {
    let (inst, g) = find(appid)?;
    let title = match option(kind) {
        Some((o, on)) => (if on { o.on } else { o.off }).to_string(),
        None => KINDS.iter().find(|k| k.0 == kind).ok_or("Unknown repair")?.1.to_string(),
    };
    let mut p = Plan { kind: kind.into(), appid, game: g.name.clone(), title, summary: String::new(), changes: vec![], notes: vec![], blocked: None };
    match kind {
        k if option(k).is_some_and(|(o, _)| matches!(o.edit, Edit::Overlay)) => {
            let on = option(k).is_some_and(|x| x.1);
            let file = steam::user_config(&inst.root).ok_or("Could not find your Steam user settings (userdata/…/config/localconfig.vdf). Start Steam once and log in.")?;
            let v = Vdf::load(&file).ok_or("Could not read localconfig.vdf")?;
            let cur = overlay_value(&v, appid);
            let off_now = cur.as_deref() == Some("0");
            if off_now == on {
                p.blocked = Some("Nothing to change: the overlay is already set that way for this game.".into());
            }
            p.summary = (if on { "Turns the Steam overlay off for this game only. The overlay hooks into the game's rendering, and turning it off fixes some crashes at launch, stutter and black screens." } else { "Turns the Steam overlay back on for this game." }).into();
            let label = |off: bool| if off { "Steam overlay: off for this game" } else { "Steam overlay: on" };
            p.changes.push(Change { target: file.display().to_string(), action: "edit".into(), before: label(off_now).into(), after: label(on).into() });
            p.notes.push("A copy of localconfig.vdf is saved before anything is written.".into());
            p.notes.push("This is the same switch as the game's Properties > General > Enable the Steam Overlay while in-game. If the overlay still shows up, check that switch in Steam.".into());
        }
        k if launch_kind(k) => {
            let file = steam::user_config(&inst.root).ok_or("Could not find your Steam user settings (userdata/…/config/localconfig.vdf). Start Steam once and log in.")?;
            let v = Vdf::load(&file).ok_or("Could not read localconfig.vdf")?;
            let before = steam::launch_options(&v, appid).unwrap_or_default();
            let mh = format!("MANGOHUD_CONFIG=output_folder={},autostart_log=5,log_duration=180", mangohud_dir().display());
            let opt = option(kind);
            let after = match (kind, &opt) {
                (_, Some((o, on))) => match (&o.edit, on) {
                    (Edit::Env(vars), true) => add_env(&before, &vars.iter().map(|v| v.to_string()).collect::<Vec<_>>()),
                    (Edit::Env(vars), false) => remove_env(&before, &vars.iter().map(|v| v.split('=').next().unwrap_or(v)).collect::<Vec<_>>()),
                    (Edit::Wrap(t), true) => add_wrap(&before, t),
                    (Edit::Wrap(t), false) => remove_wrap(&before, t),
                    _ => before.clone(),
                },
                ("proton-log-on", _) => add_env(&before, &["PROTON_LOG=1".into()]),
                ("proton-log-off", _) => remove_env(&before, &["PROTON_LOG"]),
                ("mangohud-on", _) => add_env(&before, &["MANGOHUD=1".into(), mh]),
                _ => remove_env(&before, &["MANGOHUD", "MANGOHUD_CONFIG"]),
            };
            if before.trim() == after.trim() {
                p.blocked = Some("Nothing to change: the launch options are already set that way.".into());
            }
            p.summary = match kind {
                _ if opt.is_some() => opt.map_or("", |(o, on)| if on { o.summary } else { "Removes this setting from the game's launch options again." }),
                "proton-log-on" => "Adds PROTON_LOG=1 to the game's launch options. Proton then writes a detailed log every time the game starts, which the diagnosis reads.",
                "proton-log-off" => "Removes PROTON_LOG=1 from the game's launch options so Proton stops writing logs.",
                "mangohud-on" => "Adds MangoHud to the game's launch options and tells it to record frame times for 3 minutes, starting 5 seconds after launch. The Performance page reads those recordings.",
                _ => "Removes the MangoHud settings from the game's launch options.",
            }
            .into();
            p.changes.push(Change { target: file.display().to_string(), action: "edit".into(), before: format!("Launch options: {}", show(&before)), after: format!("Launch options: {}", show(&after)) });
            p.notes.push("A copy of localconfig.vdf is saved before anything is written.".into());
            p.notes.push("Undo puts the previous launch options back.".into());
            if kind == "proton-log-on" {
                p.notes.push(format!("Logs are written to ~/steam-{appid}.log and can grow large. Turn logging off again when you are done."));
            }
            if let Some((o, true)) = opt {
                if let Some(b) = o.needs.filter(|b| crate::cmd::which(b).is_none()) {
                    p.blocked = Some(format!("{b} is not installed. Install the {} package, then try again.", if b == "gamemoderun" { "gamemode" } else { b }));
                }
                if o.id == "nvapi" && !std::path::Path::new("/sys/module/nvidia").exists() {
                    p.notes.push("No NVIDIA driver is loaded on this computer, so this setting will most likely do nothing.".into());
                }
                if inst.kind == "flatpak" && o.needs.is_some() {
                    p.notes.push("Flatpak Steam cannot run programs installed on the host. Install the matching Flatpak extension instead.".into());
                }
            }
            if kind == "mangohud-on" {
                if crate::perf::mangohud_installed().is_none() {
                    p.blocked = Some("MangoHud is not installed. Install the mangohud package (and lib32-mangohud for 32-bit games), then try again.".into());
                }
                if inst.kind == "flatpak" {
                    p.notes.push("Flatpak Steam needs the MangoHud Flatpak extension and permission to write to the recording folder.".into());
                }
            }
        }
        "prefix-reset" | "shader-reset" => {
            let src = g.library.join("steamapps").join(if kind == "prefix-reset" { "compatdata" } else { "shadercache" }).join(appid.to_string());
            if !src.is_dir() {
                return Err(if kind == "prefix-reset" { "This game has no Proton prefix to reset." } else { "This game has no shader cache to reset." }.into());
            }
            let dst = src.with_file_name(format!("{appid}.{}", stamp()));
            p.changes.push(Change { target: src.display().to_string(), action: "move".into(), before: src.display().to_string(), after: dst.display().to_string() });
            if kind == "prefix-reset" {
                p.summary = "Moves the game's Proton prefix aside. Steam builds a fresh one the next time the game starts. Nothing is deleted.".into();
                p.notes.push("Saves and settings that the game keeps inside the prefix stay in the moved folder. Steam Cloud saves download again by themselves.".into());
                p.notes.push("Undo moves the old prefix back. If a new prefix was created meanwhile, it is moved aside first.".into());
                p.notes.push("The first launch afterwards takes longer while Proton sets up the new prefix.".into());
            } else {
                p.summary = "Moves the game's shader cache aside so Steam and the driver build it again. Nothing is deleted.".into();
                p.notes.push("Expect some extra stutter the first time you play while shaders are rebuilt.".into());
                p.notes.push("Undo moves the old cache back.".into());
            }
        }
        "compat-clear" => {
            let file = inst.root.join("config/config.vdf");
            let v = Vdf::load(&file).ok_or("Could not read Steam's config.vdf")?;
            let cur = v.at(&MAPPING).and_then(|m| m.get(&appid.to_string())).and_then(|e| e.str("name")).unwrap_or_default().to_string();
            if cur.is_empty() {
                p.blocked = Some("This game is not forced to a compatibility tool.".into());
            }
            p.summary = "Removes the game's forced compatibility tool so Steam uses its default again.".into();
            p.changes.push(Change { target: file.display().to_string(), action: "edit".into(), before: format!("Compatibility tool: {}", show(&cur)), after: "Compatibility tool: Steam's default".into() });
            p.notes.push("A copy of config.vdf is saved before anything is written.".into());
            p.notes.push("Undo restores the forced tool.".into());
        }
        _ => return Err("Unknown repair".into()),
    }
    if p.blocked.is_none() && steam_running() {
        p.blocked = Some(CLOSE_STEAM.into());
    }
    Ok(p)
}

fn backup(id: &str, file: &Path) -> Result<String, String> {
    let dir = store::dir().join("backups").join(id);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dst = dir.join(file.file_name().unwrap_or_default());
    fs::copy(file, &dst).map_err(|e| format!("Could not back up {}: {e}", file.display()))?;
    Ok(dst.display().to_string())
}

fn write_vdf(file: &Path, v: &Vdf) -> Result<(), String> {
    let mut text = v.to_text();
    if fs::read(file).is_ok_and(|o| o.last() != Some(&b'\n')) {
        text.truncate(text.trim_end_matches('\n').len());
    }
    store::write_atomic(file, text.as_bytes()).map_err(|e| format!("Could not write {}: {e}", file.display()))
}

fn set_launch(file: &Path, appid: u32, value: Option<&str>) -> Result<(), String> {
    let mut v = Vdf::load(file).ok_or("Could not read localconfig.vdf")?;
    let apps = v.path_mut(&LAUNCH).ok_or("localconfig.vdf has an unexpected layout")?;
    let app = apps.child(&appid.to_string()).ok_or("localconfig.vdf has an unexpected layout")?;
    match value {
        Some(s) if !s.trim().is_empty() => {
            app.set("LaunchOptions", Vdf::Str(s.into()));
        }
        _ => {
            if app.get("LaunchOptions").is_some() {
                app.set("LaunchOptions", Vdf::Str(String::new()));
            }
        }
    }
    write_vdf(file, &v)
}

fn set_overlay(v: &mut Vdf, appid: u32, value: Option<&str>) -> Result<(), String> {
    let root = v.path_mut(&APPS[..1]).ok_or("localconfig.vdf has an unexpected layout")?;
    let apps = root.child("Apps").ok_or("localconfig.vdf has an unexpected layout")?;
    let app = apps.child(&appid.to_string()).ok_or("localconfig.vdf has an unexpected layout")?;
    match value {
        Some(x) => {
            app.set("OverlayAppEnable", Vdf::Str(x.into()));
        }
        None => {
            app.remove("OverlayAppEnable");
        }
    }
    Ok(())
}

fn read_launch(file: &Path, appid: u32) -> String {
    Vdf::load(file).and_then(|v| steam::launch_options(&v, appid)).unwrap_or_default()
}

fn records() -> Vec<Record> {
    store::load("repairs.json")
}

pub fn history() -> Vec<Record> {
    records()
}

fn strip(s: &str, prefix: &str) -> String {
    let v = s.strip_prefix(prefix).unwrap_or(s);
    if v == "(none)" {
        String::new()
    } else {
        v.into()
    }
}

pub fn apply(approved: &Plan) -> Result<Record, String> {
    let fresh = plan(&approved.kind, approved.appid)?;
    if let Some(b) = fresh.blocked {
        return Err(b);
    }
    let mut fresh = fresh;
    let same = fresh.changes.len() == approved.changes.len()
        && fresh.changes.iter().zip(&approved.changes).all(|(a, b)| a.target == b.target && a.action == b.action && a.before == b.before && (a.action == "move" || a.after == b.after));
    if !same {
        return Err("Something changed since you reviewed this repair. Review it again before applying.".into());
    }
    for (f, a) in fresh.changes.iter_mut().zip(&approved.changes) {
        if f.action == "move" {
            let (src, dst) = (Path::new(&f.before), Path::new(&a.after));
            let name_ok = dst.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&format!("{}.pd-backup-", fresh.appid)));
            if dst.parent() != src.parent() || !name_ok || dst.exists() {
                return Err("The backup location is not valid any more. Review the repair again.".into());
            }
            f.after = a.after.clone();
        }
    }
    let id = store::new_id();
    let ch = &fresh.changes[0];
    let target = PathBuf::from(&ch.target);
    let (undo, backup_path, verified) = match fresh.kind.as_str() {
        k if launch_kind(k) => {
            let b = backup(&id, &target)?;
            let before = strip(&ch.before, "Launch options: ");
            let after = strip(&ch.after, "Launch options: ");
            set_launch(&target, fresh.appid, Some(&after))?;
            let ok = read_launch(&target, fresh.appid) == after;
            (Undo::LaunchOptions { file: ch.target.clone(), appid: fresh.appid, previous: Some(before).filter(|s| !s.is_empty()), applied: after }, Some(b), ok)
        }
        "prefix-reset" | "shader-reset" => {
            fs::rename(&ch.before, &ch.after).map_err(|e| format!("Could not move {}: {e}", ch.before))?;
            let ok = Path::new(&ch.after).is_dir() && !Path::new(&ch.before).exists();
            (Undo::Move { backup: ch.after.clone(), original: ch.before.clone() }, Some(ch.after.clone()), ok)
        }
        k if option(k).is_some() => {
            let off = option(k).is_some_and(|x| x.1);
            let b = backup(&id, &target)?;
            let mut v = Vdf::load(&target).ok_or("Could not read localconfig.vdf")?;
            let previous = overlay_value(&v, fresh.appid);
            set_overlay(&mut v, fresh.appid, if off { Some("0") } else { None })?;
            write_vdf(&target, &v)?;
            let now = Vdf::load(&target).and_then(|v| overlay_value(&v, fresh.appid));
            (Undo::Overlay { file: ch.target.clone(), appid: fresh.appid, previous }, Some(b), (now.as_deref() == Some("0")) == off)
        }
        "compat-clear" => {
            let b = backup(&id, &target)?;
            let mut v = Vdf::load(&target).ok_or("Could not read config.vdf")?;
            let map = v.path_mut(&MAPPING).ok_or("config.vdf has an unexpected layout")?;
            let entry = map.remove(&fresh.appid.to_string()).map(|e| e.entries().iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()).unwrap_or_default();
            write_vdf(&target, &v)?;
            let ok = Vdf::load(&target).is_some_and(|v| v.at(&MAPPING).and_then(|m| m.get(&fresh.appid.to_string())).is_none());
            (Undo::CompatTool { file: ch.target.clone(), appid: fresh.appid, entry }, Some(b), ok)
        }
        _ => return Err("Unknown repair".into()),
    };
    let rec = Record { id, at: store::now(), plan: fresh, verified, backup: backup_path, undo, undone_at: None };
    let mut all = records();
    all.insert(0, rec.clone());
    store::save("repairs.json", &all)?;
    Ok(rec)
}

pub fn undo(id: &str) -> Result<Record, String> {
    let mut all = records();
    let rec = all.iter_mut().find(|r| r.id == id).ok_or("This repair is not in the history any more.")?;
    if rec.undone_at.is_some() {
        return Err("This repair was already undone.".into());
    }
    if steam_running() {
        return Err(CLOSE_STEAM.replace("review this change again", "undo again"));
    }
    match &rec.undo {
        Undo::LaunchOptions { file, appid, previous, applied } => {
            let f = Path::new(file);
            let cur = read_launch(f, *appid);
            if cur.trim() != applied.trim() {
                return Err(format!("The launch options were changed after this repair (they are now \"{}\"). Undo would overwrite that, so nothing was changed.", show(&cur)));
            }
            set_launch(f, *appid, previous.as_deref())?;
            if read_launch(f, *appid) != previous.clone().unwrap_or_default() {
                return Err("The old launch options could not be verified after writing them back.".into());
            }
        }
        Undo::Move { backup, original } => {
            if !Path::new(backup).is_dir() {
                return Err(format!("The backup folder {backup} no longer exists, so there is nothing to move back."));
            }
            if Path::new(original).exists() {
                let aside = format!("{original}.pd-replaced-{}", store::now());
                fs::rename(original, &aside).map_err(|e| format!("Could not move the new folder aside: {e}"))?;
            }
            fs::rename(backup, original).map_err(|e| format!("Could not move the backup back: {e}"))?;
        }
        Undo::Overlay { file, appid, previous } => {
            let f = Path::new(file);
            let mut v = Vdf::load(f).ok_or("Could not read localconfig.vdf")?;
            set_overlay(&mut v, *appid, previous.as_deref())?;
            write_vdf(f, &v)?;
        }
        Undo::CompatTool { file, appid, entry } => {
            let f = Path::new(file);
            let mut v = Vdf::load(f).ok_or("Could not read config.vdf")?;
            let map = v.path_mut(&MAPPING).ok_or("config.vdf has an unexpected layout")?;
            map.set(&appid.to_string(), Vdf::Map(entry.iter().map(|(k, s)| (k.clone(), Vdf::Str(s.clone()))).collect()));
            write_vdf(f, &v)?;
        }
    }
    rec.undone_at = Some(store::now());
    let out = rec.clone();
    store::save("repairs.json", &all)?;
    Ok(out)
}

#[derive(Serialize)]
pub struct Followup {
    pub id: String,
    pub status: &'static str,
    pub text: String,
}

fn utc_offset() -> i64 {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm.tm_gmtoff as i64
    }
}

fn span(s: i64) -> String {
    match s {
        s if s < 60 => format!("{s} s"),
        s if s < 3600 => format!("{} min", s / 60),
        s => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}

pub fn judge(at: i64, runs: &[(i64, Option<i64>)]) -> (&'static str, String) {
    let before = runs.iter().filter(|r| r.0 < at && r.1.is_some()).last().and_then(|r| r.1);
    let after: Vec<i64> = runs.iter().filter(|r| r.0 >= at).filter_map(|r| r.1).collect();
    let Some(best) = after.iter().copied().max() else {
        return ("waiting", "The game has not been played since this change. Play it, then look here again.".into());
    };
    match before.filter(|b| *b < 20) {
        Some(b) if best >= 120 => ("fixed", format!("Looks fixed. Before the change the game closed after {b} s. Since then it ran for {}.", span(best))),
        Some(b) if best < 20 => ("not-fixed", format!("Not fixed. The game still closes after {} s, like before ({b} s). Undo this change and try something else.", after.last().copied().unwrap_or(best))),
        Some(b) => ("unclear", format!("Unclear. The game ran for {}, longer than before ({b} s), but not long enough to be sure.", span(best))),
        None => ("ran", format!("The game ran for {} since this change. There was no failed launch before it to compare with.", span(best))),
    }
}

pub fn followups() -> Vec<Followup> {
    let st = steam::detect();
    let off = utc_offset();
    let mut cache: std::collections::HashMap<u32, Vec<(i64, Option<i64>)>> = Default::default();
    let now = store::now();
    records()
        .into_iter()
        .filter(|r| r.undone_at.is_none() && now.saturating_sub(r.at) < 60 * 86400)
        .filter(|r| !matches!(r.plan.kind.as_str(), "proton-log-on" | "proton-log-off" | "mangohud-on" | "mangohud-off"))
        .map(|r| {
            let id = r.plan.appid;
            let runs = cache.entry(id).or_insert_with(|| {
                st.installs
                    .iter()
                    .find_map(|i| i.games.iter().find(|g| g.appid == id).map(|g| crate::logs::sessions(&i.root, id, &g.install_dir)))
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|(s, _)| Some((crate::logs::stamp(&format!("[{}]", s.start))?.1 - off, s.seconds)))
                    .collect()
            });
            let (status, text) = judge(r.at as i64, runs);
            Followup { id: r.id, status, text }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_switch_round_trips() {
        let mut v = Vdf::parse("\"UserLocalConfigStore\"\n{\n\t\"Software\"\n\t{\n\t}\n}\n").unwrap();
        set_overlay(&mut v, 730, Some("0")).unwrap();
        let back = Vdf::parse(&v.to_text()).unwrap();
        assert_eq!(overlay_value(&back, 730).as_deref(), Some("0"));
        let mut back = back;
        set_overlay(&mut back, 730, None).unwrap();
        assert_eq!(overlay_value(&back, 730), None);
    }

    #[test]
    fn judges_fixes() {
        assert_eq!(judge(100, &[(10, Some(4)), (50, Some(5))]).0, "waiting");
        assert_eq!(judge(100, &[(10, Some(4)), (150, Some(1500))]).0, "fixed");
        assert_eq!(judge(100, &[(10, Some(4)), (150, Some(6))]).0, "not-fixed");
        assert_eq!(judge(100, &[(10, Some(4)), (150, Some(60))]).0, "unclear");
        assert_eq!(judge(100, &[(10, Some(900)), (150, Some(60))]).0, "ran");
    }

    #[test]
    fn launch_option_edits() {
        assert_eq!(add_env("", &["PROTON_LOG=1".into()]), "PROTON_LOG=1 %command%");
        assert_eq!(add_env("-novid", &["PROTON_LOG=1".into()]), "PROTON_LOG=1 %command% -novid");
        assert_eq!(add_env("gamemoderun %command%", &["PROTON_LOG=1".into()]), "PROTON_LOG=1 gamemoderun %command%");
        assert_eq!(add_env("PROTON_LOG=1 %command%", &["PROTON_LOG=1".into()]), "PROTON_LOG=1 %command%");
        assert_eq!(remove_env("PROTON_LOG=1 %command%", &["PROTON_LOG"]), "");
        assert_eq!(add_wrap("PROTON_LOG=1 %command% -x", &["gamemoderun"]), "PROTON_LOG=1 gamemoderun %command% -x");
        assert_eq!(add_wrap("", &["gamescope", "-f", "--"]), "gamescope -f -- %command%");
        assert_eq!(remove_wrap("gamescope -f -- %command%", &["gamescope", "-f", "--"]), "");
        assert_eq!(remove_wrap("A=1 gamemoderun %command% -x", &["gamemoderun"]), "A=1 %command% -x");
        assert_eq!(remove_env("PROTON_NO_ESYNC=1 PROTON_NO_FSYNC=1 %command%", &["PROTON_NO_ESYNC", "PROTON_NO_FSYNC"]), "");
        assert_eq!(remove_env("MANGOHUD=1 MANGOHUD_CONFIG=a,b gamemoderun %command% -x", &["MANGOHUD", "MANGOHUD_CONFIG"]), "gamemoderun %command% -x");
    }
}
