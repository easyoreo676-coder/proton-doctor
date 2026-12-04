use crate::system::home;
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Serialize, Clone)]
pub struct Other {
    pub source: &'static str,
    pub id: String,
    pub name: String,
    pub flatpak: bool,
    pub runner: Option<String>,
    pub runner_present: Option<bool>,
    pub prefix: Option<PathBuf>,
    pub exe: Option<PathBuf>,
    pub install_dir: Option<PathBuf>,
    pub logs: Vec<PathBuf>,
}

impl Other {
    pub fn key(&self) -> String {
        format!("{}:{}", self.source, self.id)
    }
}

fn yaml(text: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let mut section = String::new();
    for l in text.lines() {
        if l.trim_start().starts_with('#') || l.trim().is_empty() {
            continue;
        }
        let indent = l.len() - l.trim_start().len();
        let Some((k, v)) = l.trim().split_once(':') else { continue };
        let v = v.trim().trim_matches(|c| c == '"' || c == '\'').to_string();
        if indent == 0 {
            section = k.to_string();
            if !v.is_empty() {
                out.push((String::new(), k.to_string(), v));
            }
        } else if indent <= 4 {
            out.push((section.clone(), k.trim().to_string(), v));
        }
    }
    out
}

fn get<'a>(y: &'a [(String, String, String)], sec: &str, key: &str) -> Option<&'a str> {
    y.iter().find(|(s, k, _)| s == sec && k == key).map(|(_, _, v)| v.as_str()).filter(|v| !v.is_empty())
}

fn expand(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(r) => home().join(r),
        None => PathBuf::from(p),
    }
}

fn title(slug: &str) -> String {
    slug.split('-').filter(|w| !w.is_empty()).map(|w| {
        let mut c = w.chars();
        c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
    }).collect::<Vec<_>>().join(" ")
}

fn lutris() -> Vec<Other> {
    let h = home();
    let mut out = Vec::new();
    for (dirs, data, flatpak) in [
        (vec![h.join(".config/lutris/games"), h.join(".local/share/lutris/games")], h.join(".local/share/lutris"), false),
        (vec![h.join(".var/app/net.lutris.Lutris/config/lutris/games"), h.join(".var/app/net.lutris.Lutris/data/lutris/games")], h.join(".var/app/net.lutris.Lutris/data/lutris"), true),
    ] {
        for d in dirs {
            for e in fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if !p.extension().is_some_and(|x| x == "yml") {
                    continue;
                }
                let Ok(text) = fs::read_to_string(&p) else { continue };
                let y = yaml(&text);
                let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                let slug = stem.rsplit_once('-').filter(|(_, n)| n.bytes().all(|b| b.is_ascii_digit())).map_or(stem.as_str(), |(s, _)| s).to_string();
                let runner = y.iter().find(|(s, k, _)| s.is_empty() && k == "runner").map(|x| x.2.clone()).or_else(|| y.iter().map(|x| x.0.as_str()).find(|s| !s.is_empty() && !matches!(*s, "game" | "system")).map(String::from));
                let version = runner.as_deref().and_then(|r| get(&y, r, "version")).map(String::from);
                let runner_present = version.as_ref().map(|v| data.join("runners/wine").join(v).is_dir() || data.join("runners/proton").join(v).is_dir() || v == "system");
                let exe = get(&y, "game", "exe").map(expand);
                out.push(Other {
                    source: "lutris",
                    id: stem.clone(),
                    name: get(&y, "game", "name").map(String::from).unwrap_or_else(|| title(&slug)),
                    flatpak,
                    runner: Some([runner.clone().unwrap_or_else(|| "unknown".into()), version.clone().unwrap_or_default()].join(" ").trim().to_string()),
                    runner_present: runner_present.filter(|_| runner.as_deref() == Some("wine")),
                    prefix: get(&y, "game", "prefix").map(expand),
                    install_dir: exe.as_ref().and_then(|e| e.parent().map(Path::to_path_buf)),
                    exe,
                    logs: vec![],
                });
            }
        }
    }
    out
}

fn json(p: &Path) -> Option<serde_json::Value> {
    serde_json::from_str(&fs::read_to_string(p).ok()?).ok()
}

fn heroic() -> Vec<Other> {
    let h = home();
    let mut out = Vec::new();
    for (root, flatpak) in [(h.join(".config/heroic"), false), (h.join(".var/app/com.heroicgameslauncher.hgl/config/heroic"), true)] {
        if !root.is_dir() {
            continue;
        }
        let mut games: Vec<(String, String, Option<String>, String)> = Vec::new();
        if let Some(v) = json(&root.join("legendaryConfig/legendary/installed.json")) {
            for (k, g) in v.as_object().into_iter().flatten() {
                games.push((k.clone(), g["title"].as_str().unwrap_or(k).to_string(), g["install_path"].as_str().map(String::from), g["platform"].as_str().unwrap_or("Windows").to_string()));
            }
        }
        for (file, key) in [("gog_store/installed.json", "installed"), ("nile_config/nile/installed.json", "")] {
            if let Some(v) = json(&root.join(file)) {
                let list = if key.is_empty() { v.as_array().cloned() } else { v[key].as_array().cloned() };
                for g in list.into_iter().flatten() {
                    let id = g["appName"].as_str().or(g["id"].as_str()).unwrap_or_default().to_string();
                    let path = g["install_path"].as_str().or(g["path"].as_str()).map(String::from);
                    let name = path.as_deref().and_then(|p| Path::new(p).file_name()).map_or(id.clone(), |n| n.to_string_lossy().into_owned());
                    games.push((id, name, path, g["platform"].as_str().unwrap_or("windows").to_string()));
                }
            }
        }
        for (id, name, path, platform) in games {
            if id.is_empty() {
                continue;
            }
            let cfg = json(&root.join("GamesConfig").join(format!("{id}.json")));
            let c = cfg.as_ref().map(|v| &v[id.as_str()]);
            let wine = c.map(|c| &c["wineVersion"]);
            let bin = wine.and_then(|w| w["bin"].as_str()).map(PathBuf::from);
            let native = platform.eq_ignore_ascii_case("linux");
            let mut logs: Vec<PathBuf> = ["GamesConfig"].iter().flat_map(|d| fs::read_dir(root.join(d)).into_iter().flatten().flatten()).map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&id) && n.to_string_lossy().ends_with(".log"))).collect();
            for e in fs::read_dir(root.join("logs/games")).into_iter().flatten().flatten() {
                if e.file_name().to_string_lossy().starts_with(&id) {
                    logs.extend(fs::read_dir(e.path()).into_iter().flatten().flatten().map(|x| x.path()).filter(|p| p.extension().is_some_and(|x| x == "log")));
                }
            }
            out.push(Other {
                source: "heroic",
                name,
                flatpak,
                runner: if native { Some("Native Linux".into()) } else { wine.and_then(|w| w["name"].as_str()).map(String::from) },
                runner_present: if native { None } else { bin.as_ref().map(|b| b.exists()) },
                prefix: if native { None } else { c.and_then(|c| c["winePrefix"].as_str()).map(expand) },
                exe: None,
                install_dir: path.map(PathBuf::from),
                logs,
                id,
            });
        }
    }
    out
}

fn bottles() -> Vec<Other> {
    let h = home();
    let mut out = Vec::new();
    for (root, flatpak) in [(h.join(".local/share/bottles"), false), (h.join(".var/app/com.usebottles.bottles/data/bottles"), true)] {
        for e in fs::read_dir(root.join("bottles")).into_iter().flatten().flatten() {
            let dir = e.path();
            let Ok(text) = fs::read_to_string(dir.join("bottle.yml")) else { continue };
            let y = yaml(&text);
            let runner = get(&y, "", "Runner").map(String::from);
            let programs: Vec<&str> = y.iter().filter(|(s, k, _)| s == "External_Programs" && k == "name").map(|x| x.2.as_str()).collect();
            let name = get(&y, "", "Name").unwrap_or(&e.file_name().to_string_lossy()).to_string();
            out.push(Other {
                source: "bottles",
                id: e.file_name().to_string_lossy().into_owned(),
                name: if programs.is_empty() { name } else { format!("{name} ({})", programs.join(", ")) },
                flatpak,
                runner_present: runner.as_ref().map(|r| root.join("runners").join(r).is_dir() || r.starts_with("sys-")),
                runner,
                prefix: Some(dir.clone()),
                exe: None,
                install_dir: None,
                logs: vec![],
            });
        }
    }
    out
}

pub fn detect() -> Vec<Other> {
    let mut v = lutris();
    v.extend(heroic());
    v.extend(bottles());
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lutris_yaml() {
        let y = yaml("game:\n  exe: /g/game.exe\n  prefix: ~/Games/x\nsystem:\n  env:\n    DXVK_HUD: '1'\nwine:\n  version: wine-ge-8-26-x86_64\n");
        assert_eq!(get(&y, "game", "exe"), Some("/g/game.exe"));
        assert_eq!(get(&y, "wine", "version"), Some("wine-ge-8-26-x86_64"));
        assert_eq!(get(&y, "system", "DXVK_HUD"), Some("1"));
        assert_eq!(title("among-us"), "Among Us");
    }
}
