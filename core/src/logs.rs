use crate::{
    engine::{Confidence, Finding, Fix, Severity},
    store,
    system::home,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
};

const BUILTIN: &str = include_str!("../../rules/log-patterns.json");
const READ_LIMIT: u64 = 256 << 20;

#[derive(Serialize, Deserialize, Clone)]
pub struct Pattern {
    pub id: String,
    pub title: String,
    pub severity: String,
    pub confidence: Confidence,
    #[serde(default = "default_area")]
    pub area: String,
    pub any: Vec<String>,
    #[serde(default)]
    pub capture: Option<[String; 2]>,
    #[serde(default)]
    pub explanation: String,
    #[serde(default)]
    pub fixes: Vec<Fix>,
    #[serde(default)]
    pub repair: Option<String>,
}

fn default_area() -> String {
    "game".into()
}

#[derive(Serialize, Deserialize)]
pub struct Pack {
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    pub patterns: Vec<Pattern>,
}

#[derive(Serialize)]
pub struct PackInfo {
    pub name: String,
    pub version: String,
    pub description: String,
    pub file: Option<String>,
    pub patterns: usize,
    pub error: Option<String>,
}

pub fn rules_dir() -> PathBuf {
    store::dir().join("rules")
}

fn check(p: &Pack) -> Result<(), String> {
    for pt in &p.patterns {
        if pt.id.trim().is_empty() || pt.any.iter().all(|a| a.trim().len() < 3) {
            return Err(format!("Pattern '{}' needs an id and at least one match string of 3+ characters", pt.id));
        }
        if !matches!(pt.severity.as_str(), "critical" | "warning" | "info" | "harmless") {
            return Err(format!("Pattern '{}' has unknown severity '{}'", pt.id, pt.severity));
        }
    }
    Ok(())
}

pub fn parse_pack(text: &str) -> Result<Pack, String> {
    let p: Pack = serde_json::from_str(text).map_err(|e| format!("Not a valid rule pack: {e}"))?;
    check(&p)?;
    Ok(p)
}

pub fn packs() -> (Vec<Pattern>, Vec<PackInfo>) {
    let builtin: Pack = serde_json::from_str(BUILTIN).expect("built-in rule pack is valid");
    let mut infos = vec![PackInfo { name: builtin.name.clone(), version: builtin.version.clone(), description: builtin.description.clone(), file: None, patterns: builtin.patterns.len(), error: None }];
    let mut patterns = builtin.patterns;
    let mut files: Vec<PathBuf> = fs::read_dir(rules_dir()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    files.sort();
    for f in files {
        let file = Some(f.display().to_string());
        match fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|t| parse_pack(&t)) {
            Ok(p) => {
                infos.push(PackInfo { name: p.name, version: p.version, description: p.description, file, patterns: p.patterns.len(), error: None });
                for pt in p.patterns {
                    patterns.retain(|x| x.id != pt.id);
                    patterns.push(pt);
                }
            }
            Err(e) => infos.push(PackInfo { name: f.file_name().unwrap_or_default().to_string_lossy().into(), version: String::new(), description: String::new(), file, patterns: 0, error: Some(e) }),
        }
    }
    (patterns, infos)
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Line {
    pub n: usize,
    pub text: String,
    pub tag: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Noise {
    pub title: String,
    pub count: usize,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct LogReport {
    pub source: String,
    pub kind: String,
    pub lines: usize,
    pub bytes: u64,
    pub modified: Option<u64>,
    pub truncated: bool,
    pub findings: Vec<Finding>,
    pub noise: Vec<Noise>,
    pub unknown_errors: usize,
    pub excerpt: Vec<Line>,
}

fn clip(s: &str, n: usize) -> String {
    let t = s.trim_end();
    match t.char_indices().nth(n) {
        Some((i, _)) => format!("{}…", &t[..i]),
        None => t.to_string(),
    }
}

fn looks_error(l: &str) -> bool {
    ["err:", "Error", "ERROR", "error:", "FATAL", "Fatal", "failed", "Failed"].iter().any(|k| l.contains(k))
}

struct Hit {
    count: usize,
    first: Vec<(usize, String)>,
    captures: BTreeSet<String>,
}

pub fn analyze<I: Iterator<Item = String>>(source: &str, kind: &str, lines: I, appid: Option<u32>, patterns: &[Pattern]) -> LogReport {
    let (real, harmless): (Vec<&Pattern>, Vec<&Pattern>) = patterns.iter().partition(|p| p.severity != "harmless");
    let mut hits: Vec<Option<Hit>> = real.iter().map(|_| None).collect();
    let mut noise = vec![0usize; harmless.len()];
    let mut excerpt: Vec<Line> = Vec::new();
    let mut unknown = Vec::new();
    let mut unknown_count = 0;
    let mut total = 0;
    let mut bytes = 0u64;
    for (i, line) in lines.enumerate() {
        total = i + 1;
        bytes += line.len() as u64 + 1;
        if let Some(pi) = real.iter().position(|p| p.any.iter().any(|a| line.contains(a.as_str()))) {
            let p = real[pi];
            let h = hits[pi].get_or_insert_with(|| Hit { count: 0, first: vec![], captures: BTreeSet::new() });
            h.count += 1;
            if h.first.len() < 4 {
                h.first.push((total, clip(&line, 240)));
            }
            if let Some([a, b]) = &p.capture {
                if let Some(rest) = line.split_once(a.as_str()).map(|x| x.1) {
                    let c = rest.split_once(b.as_str()).map_or(rest, |x| x.0).trim().trim_matches(|c| c == '"' || c == '\'' || c == 'L');
                    if !c.is_empty() && h.captures.len() < 8 {
                        h.captures.insert(clip(c, 60));
                    }
                }
            }
            if excerpt.len() < 400 {
                excerpt.push(Line { n: total, text: clip(&line, 400), tag: p.severity.clone() });
            }
        } else if let Some(hi) = harmless.iter().position(|p| p.any.iter().any(|a| line.contains(a.as_str()))) {
            noise[hi] += 1;
        } else if looks_error(&line) {
            unknown_count += 1;
            if unknown.len() < 5 {
                unknown.push((total, clip(&line, 240)));
            }
            if excerpt.len() < 400 {
                excerpt.push(Line { n: total, text: clip(&line, 400), tag: "unknown".into() });
            }
        }
    }
    let mut findings: Vec<Finding> = real
        .iter()
        .zip(hits)
        .filter_map(|(p, h)| {
            let h = h?;
            let caps = h.captures.iter().cloned().collect::<Vec<_>>().join(", ");
            let title = if caps.is_empty() { p.title.replace(": {captures}", "").replace("{captures}", "") } else { p.title.replace("{captures}", &caps) };
            let sev = match p.severity.as_str() {
                "critical" => Severity::Critical,
                "warning" => Severity::Warning,
                _ => Severity::Info,
            };
            let mut f = Finding::new(sev, p.confidence, title, p.explanation.clone()).rule(&p.id, &p.area);
            for (n, t) in &h.first {
                f = f.ev(t.clone(), format!("{source}, line {n}"));
            }
            if h.count > h.first.len() {
                f = f.ev(format!("{} more matching lines", h.count - h.first.len()), source.to_string());
            }
            f.fixes = p
                .fixes
                .iter()
                .map(|x| Fix {
                    title: x.title.clone(),
                    steps: x.steps.clone(),
                    commands: x.commands.iter().map(|c| appid.map_or(c.clone(), |a| c.replace("APPID", &a.to_string()))).filter(|c| !c.contains("APPID")).collect(),
                })
                .collect();
            if let Some(a) = appid {
                f.appid = Some(a);
                if let Some(r) = &p.repair {
                    f = f.repair(r, a);
                }
            }
            Some(f)
        })
        .collect();
    if unknown_count > 0 {
        let mut f = Finding::new(
            Severity::Info,
            Confidence::Investigate,
            format!("{unknown_count} error {} Proton Doctor does not recognise", if unknown_count == 1 { "line" } else { "lines" }),
            "These lines mention an error but match no known pattern. Many are harmless, but if nothing else explains the problem, they are the place to look, or to share when asking for help.",
        )
        .rule("log.unrecognised", "game");
        for (n, t) in unknown {
            f = f.ev(t, format!("{source}, line {n}"));
        }
        f.appid = appid;
        findings.push(f);
    }
    crate::engine::sort(&mut findings);
    LogReport {
        source: source.into(),
        kind: kind.into(),
        lines: total,
        bytes,
        modified: None,
        truncated: false,
        findings,
        noise: harmless.iter().zip(noise).filter(|(_, c)| *c > 0).map(|(p, c)| Noise { title: p.title.clone(), count: c }).collect(),
        unknown_errors: unknown_count,
        excerpt,
    }
}

pub fn read_lines(path: &Path) -> std::io::Result<(impl Iterator<Item = String>, bool)> {
    let f = fs::File::open(path)?;
    let truncated = f.metadata().map(|m| m.len() > READ_LIMIT).unwrap_or(false);
    let mut r = BufReader::new(f.take(READ_LIMIT));
    Ok((
        std::iter::from_fn(move || {
            let mut buf = Vec::new();
            match r.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => None,
                Ok(_) => Some(String::from_utf8_lossy(&buf).trim_end_matches(['\n', '\r']).to_string()),
            }
        }),
        truncated,
    ))
}

pub fn analyze_file(path: &Path, kind: &str, appid: Option<u32>, patterns: &[Pattern]) -> Result<LogReport, String> {
    let (lines, truncated) = read_lines(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
    let mut r = analyze(&name, kind, lines, appid, patterns);
    r.source = path.display().to_string();
    r.truncated = truncated;
    r.modified = mtime(path);
    Ok(r)
}

pub fn mtime(p: &Path) -> Option<u64> {
    fs::metadata(p).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs())
}

#[derive(Serialize, Clone)]
pub struct LogFile {
    pub path: String,
    pub kind: String,
    pub label: String,
    pub appid: Option<u32>,
    pub bytes: u64,
    pub modified: Option<u64>,
}

pub fn proton_log_dirs() -> Vec<PathBuf> {
    let mut d = vec![home(), home().join(".var/app/com.valvesoftware.Steam")];
    if let Some(p) = std::env::var_os("PROTON_LOG_DIR") {
        d.push(p.into());
    }
    d
}

pub fn proton_log(appid: u32) -> Option<PathBuf> {
    proton_log_dirs().into_iter().map(|d| d.join(format!("steam-{appid}.log"))).filter(|p| p.is_file()).max_by_key(|p| mtime(p))
}

pub fn list(steam_roots: &[PathBuf]) -> Vec<LogFile> {
    let mut out = Vec::new();
    for d in proton_log_dirs() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(id) = name.strip_prefix("steam-").and_then(|n| n.strip_suffix(".log")).and_then(|n| n.parse::<u32>().ok()) else { continue };
            let p = e.path();
            out.push(LogFile { label: format!("Proton log for app {id}"), kind: "proton".into(), appid: Some(id), bytes: e.metadata().map_or(0, |m| m.len()), modified: mtime(&p), path: p.display().to_string() });
        }
    }
    let steam = [
        ("console-linux.txt", "Steam console (current session)"),
        ("console-linux.previous.txt", "Steam console (previous session)"),
        ("compat_log.txt", "Steam compatibility tool log"),
        ("content_log.txt", "Steam download log"),
    ];
    for r in steam_roots {
        for (f, label) in steam {
            let p = r.join("logs").join(f);
            if let Ok(m) = fs::metadata(&p) {
                out.push(LogFile { path: p.display().to_string(), kind: "steam".into(), label: label.into(), appid: None, bytes: m.len(), modified: mtime(&p) });
            }
        }
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified));
    out
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Session {
    pub start: String,
    pub end: Option<String>,
    pub seconds: Option<i64>,
    pub lines: usize,
}

pub(crate) fn stamp(l: &str) -> Option<(&str, i64)> {
    let s = l.strip_prefix('[')?.get(..19)?;
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (n(0, 4)?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?, n(17, 19)?);
    let (y2, m2) = if mo <= 2 { (y - 1, mo + 9) } else { (y, mo - 3) };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * m2 + 2) / 5 + d - 1;
    let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468;
    Some((s, days * 86400 + h * 3600 + mi * 60 + se))
}

pub fn sessions(root: &Path, appid: u32, install_dir: &Path) -> Vec<(Session, Vec<String>)> {
    let mut lines: Vec<String> = Vec::new();
    for f in ["console-linux.previous.txt", "console-linux.txt"] {
        if let Ok((it, _)) = read_lines(&root.join("logs").join(f)) {
            lines.extend(it);
        }
    }
    let add = format!("for gameID {appid}");
    let stop = format!("game stopped [gameid={appid}]");
    let prefix = format!("compatdata/{appid}/");
    let dir = install_dir.display().to_string();
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let mut floor = 0;
    let mut i = 0;
    while i < lines.len() {
        let l = &lines[i];
        if start.is_none() && l.contains("Adding process") && l.ends_with(&add) {
            let from = i.saturating_sub(80).max(floor);
            let s = (from..i).find(|&j| lines[j].contains(&prefix) || lines[j].contains(&dir)).unwrap_or(i);
            start = Some(s);
        } else if let Some(s) = start {
            if l.contains(&stop) {
                let mut e = i;
                while e + 1 < lines.len() && lines[e + 1].contains("Removing process") && lines[e + 1].ends_with(&add) {
                    e += 1;
                }
                out.push(make_session(&lines[s..=e], true));
                start = None;
                floor = e + 1;
                i = e;
            }
        }
        i += 1;
    }
    if let Some(s) = start {
        out.push(make_session(&lines[s..], false));
    }
    let n = out.len();
    out.into_iter().skip(n.saturating_sub(10)).collect()
}

fn make_session(chunk: &[String], ended: bool) -> (Session, Vec<String>) {
    let first = chunk.iter().find_map(|l| stamp(l));
    let last = if ended { chunk.iter().rev().find_map(|l| stamp(l)) } else { None };
    let keep = &chunk[chunk.len().saturating_sub(20000)..];
    (
        Session {
            start: first.map(|f| f.0.to_string()).unwrap_or_default(),
            end: last.map(|l| l.0.to_string()),
            seconds: first.zip(last).map(|(a, b)| b.1 - a.1),
            lines: chunk.len(),
        },
        keep.to_vec(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_and_separates_noise() {
        let (p, _) = packs();
        let log = "fixme:heap:foo\nerr:module:import_dll Library MSVCP140.dll (which is needed by L\"game.exe\") not found\nwine: Unhandled page fault on read access\nsomething Error weird\nERROR: ld.so: object 'x' cannot be preloaded";
        let r = analyze("t.log", "proton", log.lines().map(String::from), Some(42), &p);
        let titles: Vec<_> = r.findings.iter().map(|f| f.title.as_str()).collect();
        assert!(titles.iter().any(|t| t.contains("MSVCP140.dll")), "{titles:?}");
        assert!(titles.contains(&"The game crashed"));
        assert_eq!(r.unknown_errors, 1);
        assert_eq!(r.noise.iter().map(|n| n.count).sum::<usize>(), 2);
        let dll = r.findings.iter().find(|f| f.rule == "log.missing-dll").unwrap();
        assert!(dll.fixes.iter().any(|f| f.commands.iter().any(|c| c == "protontricks 42 vcrun2022")));
    }

    #[test]
    fn finds_sessions() {
        assert_eq!(stamp("[2026-11-05 14:59:52] x").unwrap().1 - stamp("[2026-11-05 14:59:40] y").unwrap().1, 12);
        assert_eq!(stamp("[1970-01-02 00:00:00]").unwrap().1, 86400);
    }
}
