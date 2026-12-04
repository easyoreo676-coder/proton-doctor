use crate::{
    logs::{self, Pattern},
    store,
};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

#[derive(Serialize, Clone)]
pub struct Event {
    pub seq: u64,
    pub at: u64,
    pub kind: &'static str,
    pub appid: u32,
    pub title: String,
    pub text: String,
    pub severity: String,
}

struct Run {
    appid: u32,
    started: u64,
    log: Option<PathBuf>,
    log_pos: u64,
    seen: HashSet<String>,
}

#[derive(Default)]
pub struct Watcher {
    pos: HashMap<PathBuf, u64>,
    runs: HashMap<PathBuf, Run>,
    seq: u64,
}

fn read_from(p: &Path, pos: &mut u64) -> Vec<String> {
    let Ok(mut f) = fs::File::open(p) else { return vec![] };
    let len = f.metadata().map_or(0, |m| m.len());
    if len < *pos {
        *pos = 0;
    }
    if len == *pos || f.seek(SeekFrom::Start(*pos)).is_err() {
        return vec![];
    }
    let mut buf = Vec::new();
    let _ = f.take((len - *pos).min(8 << 20)).read_to_end(&mut buf);
    let end = buf.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    *pos += end as u64;
    String::from_utf8_lossy(&buf[..end]).lines().map(String::from).collect()
}

fn game_id(line: &str, marker: &str) -> Option<u32> {
    let rest = &line[line.find(marker)? + marker.len()..];
    rest.trim_end_matches(']').trim().parse().ok()
}

impl Watcher {
    fn event(&mut self, out: &mut Vec<Event>, kind: &'static str, appid: u32, title: String, text: String, severity: &str) {
        self.seq += 1;
        out.push(Event { seq: self.seq, at: store::now(), kind, appid, title, text, severity: severity.into() });
    }

    fn scan(&mut self, run_key: &Path, lines: &[String], patterns: &[Pattern], out: &mut Vec<Event>) {
        let mut found = Vec::new();
        if let Some(run) = self.runs.get_mut(run_key) {
            for l in lines {
                let Some(p) = patterns.iter().find(|p| p.severity != "harmless" && p.any.iter().any(|a| l.contains(a.as_str()))) else { continue };
                if matches!(p.severity.as_str(), "critical" | "warning") && run.seen.insert(p.id.clone()) {
                    found.push((run.appid, p.title.replace(": {captures}", "").replace("{captures}", ""), p.explanation.clone(), p.severity.clone()));
                }
            }
        }
        for (id, t, x, s) in found {
            self.event(out, "finding", id, t, x, &s);
        }
    }

    pub fn tick(&mut self, roots: &[PathBuf], patterns: &[Pattern]) -> Vec<Event> {
        let mut out = Vec::new();
        for root in roots {
            let console = root.join("logs/console-linux.txt");
            let Ok(meta) = fs::metadata(&console) else { continue };
            let first = !self.pos.contains_key(&console);
            let pos = self.pos.entry(console.clone()).or_insert(if first { meta.len() } else { 0 });
            let lines = read_from(&console, pos);
            let mut game_lines = Vec::new();
            for l in &lines {
                if let Some(id) = l.contains("Adding process").then(|| game_id(l, "for gameID ")).flatten() {
                    if self.runs.get(&console).is_none_or(|r| r.appid != id) {
                        let log = logs::proton_log_dirs().into_iter().map(|d| d.join(format!("steam-{id}.log"))).find(|p| p.parent().is_some_and(Path::is_dir));
                        let log_pos = log.as_deref().and_then(|p| fs::metadata(p).ok()).filter(|m| m.modified().is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() < 30))).map_or(0, |m| m.len());
                        self.runs.insert(console.clone(), Run { appid: id, started: store::now(), log, log_pos, seen: HashSet::new() });
                        self.event(&mut out, "started", id, "Game started".into(), "Proton Doctor is watching its logs for known problems.".into(), "info");
                    }
                } else if let Some(id) = l.contains("game stopped").then(|| game_id(l, "[gameid=")).flatten() {
                    self.scan(&console, &std::mem::take(&mut game_lines), patterns, &mut out);
                    if let Some(run) = self.runs.remove(&console).filter(|r| r.appid == id) {
                        let secs = store::now().saturating_sub(run.started);
                        if secs < 20 {
                            self.event(&mut out, "short", id, format!("The game closed after {secs} seconds"), "That usually means it crashed while starting. Open Proton Doctor and diagnose the game.".into(), "warning");
                        } else {
                            self.event(&mut out, "stopped", id, "Game closed".into(), format!("It ran for {} min.", secs / 60), "info");
                        }
                    }
                } else if self.runs.contains_key(&console) {
                    game_lines.push(l.clone());
                }
            }
            self.scan(&console, &game_lines, patterns, &mut out);
            let proton = self.runs.get_mut(&console).and_then(|r| {
                let p = r.log.clone()?;
                Some(read_from(&p, &mut r.log_pos))
            });
            if let Some(lines) = proton {
                self.scan(&console, &lines, patterns, &mut out);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_a_short_launch() {
        let root = std::env::temp_dir().join(format!("pd-watch-{}", std::process::id()));
        fs::create_dir_all(root.join("logs")).unwrap();
        let c = root.join("logs/console-linux.txt");
        fs::write(&c, "[2026-01-01 10:00:00] old line\n").unwrap();
        let (p, _) = logs::packs();
        let mut w = Watcher::default();
        assert!(w.tick(&[root.clone()], &p).is_empty());
        let mut f = fs::OpenOptions::new().append(true).open(&c).unwrap();
        std::io::Write::write_all(&mut f, b"[2026-01-01 10:00:01] Adding process 42 for gameID 730\nwine: Unhandled page fault on read access\n[2026-01-01 10:00:03] Game Recording - game stopped [gameid=730]\n").unwrap();
        let kinds: Vec<_> = w.tick(&[root.clone()], &p).into_iter().map(|e| e.kind).collect();
        assert_eq!(kinds, ["started", "finding", "short"]);
        fs::remove_dir_all(root).unwrap();
    }
}
