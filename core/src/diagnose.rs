use crate::{
    engine::{fix, sort, Confidence::*, Finding, Severity::*},
    logs::{self, LogReport, Session},
    steam::{self, Game, Install},
    store,
    system::writable,
    vdf::Vdf,
    Snapshot,
};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Serialize, Deserialize, Clone)]
pub struct Logging {
    pub launch_options: Option<String>,
    pub proton_log: bool,
    pub mangohud: bool,
    pub config_file: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Diagnosis {
    pub id: String,
    pub appid: u32,
    pub game: String,
    pub at: u64,
    pub verdict: String,
    pub summary: String,
    pub next: Vec<String>,
    pub findings: Vec<Finding>,
    pub logs: Vec<LogReport>,
    pub sessions: Vec<Session>,
    pub logging: Logging,
    pub compat: String,
    #[serde(default)]
    pub key: Option<String>,
}

fn has_dir(dir: &Path, names: &[&str]) -> Option<String> {
    let lower: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let mut stack = vec![(dir.to_path_buf(), 0)];
    while let Some((d, depth)) = stack.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            if !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let n = e.file_name().to_string_lossy().to_lowercase();
            if lower.contains(&n) {
                return Some(e.path().display().to_string());
            }
            if depth < 1 {
                stack.push((e.path(), depth + 1));
            }
        }
    }
    None
}

fn game_checks(g: &Game) -> Vec<Finding> {
    let mut out = vec![];
    let id = g.appid;
    if let Some(p) = &g.compat.prefix {
        let pfx = p.join("pfx");
        let missing: Vec<&str> = ["pfx/system.reg", "pfx/user.reg", "pfx/drive_c/windows/system32"].into_iter().filter(|f| !p.join(f).exists()).collect();
        if pfx.exists() && !missing.is_empty() {
            let mut f = Finding::new(Warning, Likely, "The game's Proton prefix is incomplete", "The Proton prefix is the Windows environment Proton keeps for this game. Some of its core files are missing, so Wine may fail to start inside it.").rule("game.prefix-incomplete", "game").game(id);
            for m in missing {
                f = f.ev(format!("{} is missing", p.join(m).display()), "Prefix check");
            }
            out.push(f.repair("prefix-reset", id).fix(fix("Reset the prefix", &["Move the prefix aside so Steam builds a fresh one on the next launch. The old one is kept so you can undo."])));
        }
        if !writable(p) {
            out.push(
                Finding::new(Critical, Confirmed, "The game's Proton prefix is not writable", "Proton has to write into the prefix every time the game starts. Your user cannot write to it, so the game will fail to launch or to save.")
                    .rule("game.prefix-readonly", "storage")
                    .game(id)
                    .ev(format!("{} is not writable by your user", p.display()), "File permission check")
                    .fix(Some(crate::engine::Fix { title: "Take ownership of the prefix".into(), steps: vec!["Make your user the owner of the prefix folder.".into()], commands: vec![format!("sudo chown -R \"$USER\": \"{}\"", p.display())] })),
            );
        }
    }
    if g.files_present && !writable(&g.install_dir) {
        out.push(
            Finding::new(Warning, Confirmed, "The game folder is not writable", "Steam cannot update the game, and games that save settings next to their files will fail to save.")
                .rule("game.dir-readonly", "storage")
                .game(id)
                .ev(format!("{} is not writable by your user", g.install_dir.display()), "File permission check"),
        );
    }
    if let Some(d) = has_dir(&g.install_dir, &["EasyAntiCheat", "EasyAntiCheat_EOS", "BattlEye"]) {
        out.push(
            Finding::new(Info, Possible, "The game ships with anti-cheat", "Anti-cheat only works under Proton when the developer has enabled Linux support. Single-player parts usually work either way. If online play fails, this is the likely reason.")
                .rule("game.anticheat", "game")
                .game(id)
                .ev(format!("Found {d}"), "Game folder")
                .fix(fix("Check whether Linux is allowed", &["Look the game up on areweanticheatyet.com or ProtonDB."])),
        );
    }
    out
}

fn short_runs(sessions: &[Session], id: u32) -> Option<Finding> {
    let ended: Vec<&Session> = sessions.iter().filter(|s| s.seconds.is_some()).collect();
    let last = ended.last()?;
    let secs = last.seconds?;
    if secs >= 20 {
        return None;
    }
    let streak = ended.iter().rev().take_while(|s| s.seconds.is_some_and(|x| x < 20)).count();
    let mut f = Finding::new(
        Warning,
        if streak >= 2 { Likely } else { Possible },
        format!("The game closed {secs} seconds after starting"),
        "A run this short usually means the game crashed or gave up during startup. Unless you closed it yourself, the log of that launch below is the best clue.",
    )
    .rule("game.short-run", "game")
    .game(id);
    for s in ended.iter().rev().take(4) {
        f = f.ev(format!("Started {}, closed after {} s", s.start, s.seconds.unwrap_or(0)), "Steam console log");
    }
    Some(f)
}

fn compat_label(g: &Game, inst: &Install) -> String {
    if let Some(f) = &g.compat.forced {
        return format!("{f} (set for this game)");
    }
    if let Some(t) = &g.compat.last_tool {
        let name = inst.proton.iter().find(|p| p.path.ends_with(t)).map_or(t.clone(), |p| p.name.clone());
        return format!("{name} (last used)");
    }
    if g.compat.prefix.is_some() {
        return "Proton (version unknown)".into();
    }
    "No Proton prefix: native Linux, or not launched yet".into()
}

pub fn diagnose(snap: &Snapshot, appid: u32) -> Result<Diagnosis, String> {
    let (inst, g) = snap
        .steam
        .installs
        .iter()
        .find_map(|i| i.games.iter().find(|g| g.appid == appid).map(|g| (i, g)))
        .ok_or("This game is no longer installed in any Steam library Proton Doctor can see.")?;
    let settings = store::settings();
    let (patterns, _) = logs::packs();
    let mut findings: Vec<Finding> = snap.findings.iter().filter(|f| f.appid.is_none() || f.appid == Some(appid)).cloned().collect();
    findings.extend(game_checks(g));

    let mut reports = Vec::new();
    let proton_path = logs::proton_log(appid);
    if let Some(p) = &proton_path {
        if let Ok(mut r) = logs::analyze_file(p, "proton", Some(appid), &patterns) {
            if let (Some(m), Some(lp)) = (r.modified, g.last_played) {
                if m + 120 < lp {
                    for f in &mut r.findings {
                        f.evidence.push(crate::engine::Evidence { fact: "This log is older than the game's last launch, so it may describe an earlier problem".into(), source: "File dates".into() });
                    }
                }
            }
            reports.push(r);
        }
    }
    let mut sessions = Vec::new();
    if settings.read_console {
        let runs = logs::sessions(&inst.root, appid, &g.install_dir);
        if let Some((s, lines)) = runs.last() {
            let mut r = logs::analyze(&format!("Steam console, launch at {}", s.start), "steam-session", lines.iter().cloned(), Some(appid), &patterns);
            r.findings.retain(|f| f.rule != "log.unrecognised" || proton_path.is_none());
            reports.push(r);
        }
        sessions = runs.into_iter().map(|r| r.0).collect();
        findings.extend(short_runs(&sessions, appid));
    }
    for r in &reports {
        for f in &r.findings {
            if !findings.iter().any(|x| x.rule == f.rule && x.title == f.title) {
                findings.push(f.clone());
            }
        }
    }
    sort(&mut findings);

    let cfg_path = steam::user_config(&inst.root);
    let opts = cfg_path.as_deref().and_then(Vdf::load).and_then(|v| steam::launch_options(&v, appid));
    let o = opts.clone().unwrap_or_default();
    let logging = Logging {
        proton_log: o.split_whitespace().any(|t| t == "PROTON_LOG=1"),
        mangohud: o.split_whitespace().any(|t| t == "MANGOHUD=1" || t == "mangohud"),
        launch_options: opts.filter(|s| !s.trim().is_empty()),
        config_file: cfg_path.map(|p| p.display().to_string()),
    };
    let serious = findings.iter().filter(|f| f.severity != Info && !matches!(f.confidence, Investigate)).count();
    let uses_proton = g.compat.prefix.is_some() || g.compat.forced.is_some();
    let mut next = Vec::new();
    let (verdict, summary) = if findings.iter().any(|f| f.severity == Critical && matches!(f.confidence, Confirmed | Likely)) {
        ("problems", format!("Found {} that can stop this game from working. Start with the first one.", if serious == 1 { "a problem".into() } else { format!("{serious} problems") }))
    } else if serious > 0 {
        ("possible", format!("Found {} worth checking. None of them is certain to be the cause.", if serious == 1 { "one thing".into() } else { format!("{serious} things") }))
    } else {
        ("unknown", "No cause found in the files, settings and logs Proton Doctor can read.".to_string())
    };
    if proton_path.is_none() && uses_proton {
        next.push("Turn on Proton logging, start the game once until the problem happens, then diagnose again. The Proton log shows far more than Steam's own log.".into());
    }
    if verdict == "unknown" && sessions.is_empty() {
        next.push("Steam's log has no recent launch of this game. Start it from Steam, then diagnose again.".into());
    }
    if verdict != "problems" {
        next.push("Search for the game on ProtonDB to see which Proton version and launch options work for other players.".into());
    }
    let d = Diagnosis {
        id: store::new_id(),
        appid,
        game: g.name.clone(),
        at: store::now(),
        verdict: verdict.into(),
        summary,
        next,
        findings,
        logs: reports,
        sessions,
        logging,
        compat: compat_label(g, inst),
        key: None,
    };
    remember(&d, settings.history_limit)?;
    Ok(d)
}

fn remember(d: &Diagnosis, limit: usize) -> Result<(), String> {
    let mut hist: Vec<Diagnosis> = store::load("diagnoses.json");
    let mut stored = d.clone();
    for l in &mut stored.logs {
        l.excerpt.truncate(150);
    }
    hist.insert(0, stored);
    hist.truncate(limit.max(1));
    store::save("diagnoses.json", &hist)
}

pub fn diagnose_other(snap: &Snapshot, key: &str) -> Result<Diagnosis, String> {
    let o = snap.others.iter().find(|o| o.key() == key).ok_or("This game is no longer listed by its launcher.")?;
    let launcher = match o.source {
        "lutris" => "Lutris",
        "heroic" => "Heroic",
        _ => "Bottles",
    };
    let settings = store::settings();
    let (patterns, _) = logs::packs();
    let mut findings: Vec<Finding> = snap.findings.iter().filter(|f| f.appid.is_none() && f.area != "steam").cloned().collect();
    let pick = fix("Pick another version", &[&format!("Open the game's settings in {launcher} and choose a Wine or Proton version that is installed, or install the missing one from {launcher}'s runner manager.")]);
    if let (Some(r), Some(false)) = (&o.runner, o.runner_present) {
        findings.push(Finding::new(Critical, Confirmed, "The Wine or Proton version this game uses is missing", format!("{launcher} is set to start this game with {r}, but that version is not installed any more. The game cannot start.")).rule("other.runner-missing", "game").ev(format!("Runner: {r}"), format!("{launcher} settings")).fix(pick));
    }
    if let Some(p) = &o.prefix {
        if !p.exists() {
            findings.push(Finding::new(Info, Possible, "The Wine prefix does not exist yet", format!("{launcher} creates it the first time the game starts. If the game has run before, the prefix was moved or deleted.")).rule("other.prefix-missing", "game").ev(format!("{} does not exist", p.display()), "File check"));
        } else if !writable(p) {
            findings.push(
                Finding::new(Critical, Confirmed, "The Wine prefix is not writable", "Wine has to write into the prefix every time the game starts. Your user cannot write to it.")
                    .rule("other.prefix-readonly", "storage")
                    .ev(format!("{} is not writable by your user", p.display()), "File permission check")
                    .fix(Some(crate::engine::Fix { title: "Take ownership of the prefix".into(), steps: vec!["Make your user the owner of the prefix folder.".into()], commands: vec![format!("sudo chown -R \"$USER\": \"{}\"", p.display())] })),
            );
        }
    }
    if let Some(e) = o.exe.as_ref().filter(|e| !e.exists()) {
        findings.push(Finding::new(Critical, Confirmed, "The game's program file is missing", format!("{launcher} starts this game from a file that no longer exists. The game was moved, deleted, or is on a drive that is not mounted.")).rule("other.exe-missing", "game").ev(format!("{} does not exist", e.display()), format!("{launcher} settings")));
    }
    if let Some(d) = o.install_dir.as_ref().filter(|d| !d.exists()) {
        findings.push(Finding::new(Critical, Confirmed, "The game's folder is missing", format!("{launcher} lists this game as installed, but its folder is gone or on a drive that is not mounted.")).rule("other.dir-missing", "storage").ev(format!("{} does not exist", d.display()), format!("{launcher} settings")));
    }
    if o.flatpak {
        if let Some(p) = o.install_dir.as_ref().or(o.prefix.as_ref()).filter(|p| !p.starts_with(crate::system::home())) {
            findings.push(Finding::new(Info, Possible, format!("Flatpak {launcher} may not see this folder"), "Flatpak apps can only reach folders they were given permission for. Games outside your home folder often need an extra permission.").rule("other.flatpak-access", "storage").ev(format!("{} is outside your home folder", p.display()), "Launcher settings").fix(fix("Give the launcher access", &["Use Flatseal, or run: flatpak override --user --filesystem=PATH followed by the launcher's app ID."])));
        }
    }
    let mut files = o.logs.clone();
    files.sort_by_key(|p| std::cmp::Reverse(logs::mtime(p)));
    let mut reports = Vec::new();
    for f in files.iter().take(2) {
        if let Ok(r) = logs::analyze_file(f, "launcher", None, &patterns) {
            for x in &r.findings {
                if !findings.iter().any(|y| y.rule == x.rule && y.title == x.title) {
                    findings.push(x.clone());
                }
            }
            reports.push(r);
        }
    }
    sort(&mut findings);
    let serious = findings.iter().filter(|f| f.severity != Info && !matches!(f.confidence, Investigate)).count();
    let (verdict, summary) = if findings.iter().any(|f| f.severity == Critical && matches!(f.confidence, Confirmed | Likely)) {
        ("problems", "Found a problem that can stop this game from working. Start with the first one.".to_string())
    } else if serious > 0 {
        ("possible", format!("Found {serious} thing{} worth checking. None of them is certain to be the cause.", if serious == 1 { "" } else { "s" }))
    } else {
        ("unknown", "No cause found in the files and settings Proton Doctor can read.".to_string())
    };
    let mut next = Vec::new();
    if reports.is_empty() {
        next.push(match o.source {
            "lutris" => "Start the game from Lutris, then use Show logs in the game's menu and save the log. Import it in the Log analyzer.",
            "heroic" => "Start the game from Heroic once so it writes a log, then diagnose again.",
            _ => "Turn on logging in the bottle's settings, start the program, then import the log in the Log analyzer.",
        }.to_string());
    }
    let d = Diagnosis {
        id: store::new_id(),
        appid: 0,
        game: o.name.clone(),
        at: store::now(),
        verdict: verdict.into(),
        summary,
        next,
        findings,
        logs: reports,
        sessions: vec![],
        logging: Logging { launch_options: None, proton_log: false, mangohud: false, config_file: None },
        compat: format!("{launcher}{}", o.runner.as_deref().map(|r| format!(", {r}")).unwrap_or_default()),
        key: Some(key.into()),
    };
    remember(&d, settings.history_limit)?;
    Ok(d)
}

pub fn history() -> Vec<Diagnosis> {
    store::load("diagnoses.json")
}
