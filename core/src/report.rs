use crate::{diagnose::Diagnosis, engine::Finding, store, system::home, Snapshot};
use serde::Serialize;
use std::{collections::BTreeMap, fmt::Write, fs};

#[derive(Serialize)]
pub struct Redaction {
    pub kind: String,
    pub count: usize,
}

#[derive(Serialize)]
pub struct Report {
    pub title: String,
    pub text: String,
    pub redacted: bool,
    pub redactions: Vec<Redaction>,
}

fn date(t: u64) -> String {
    let days = (t / 86400) as i64;
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y}-{m:02}-{d:02} {:02}:{:02} UTC", t % 86400 / 3600, t % 3600 / 60)
}

pub fn date_name(t: u64) -> String {
    date(t)[..10].to_string()
}

fn sev(f: &Finding) -> &'static str {
    match f.severity {
        crate::engine::Severity::Critical => "Blocks games",
        crate::engine::Severity::Warning => "Needs attention",
        crate::engine::Severity::Info => "Note",
    }
}

fn conf(f: &Finding) -> &'static str {
    match f.confidence {
        crate::engine::Confidence::Confirmed => "confirmed",
        crate::engine::Confidence::Likely => "highly likely",
        crate::engine::Confidence::Possible => "possible",
        crate::engine::Confidence::Investigate => "needs investigation",
    }
}

fn gb(b: u64) -> String {
    format!("{:.1} GB", b as f64 / (1u64 << 30) as f64)
}

fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

pub fn markdown(s: &Snapshot, d: Option<&Diagnosis>, logs: bool) -> (String, String) {
    let title = d.map_or_else(|| "System".to_string(), |d| d.game.clone());
    let mut o = String::new();
    let _ = writeln!(o, "# Proton Doctor report: {title}\n");
    let _ = writeln!(o, "Generated {} by Proton Doctor {}.\n", date(store::now()), env!("CARGO_PKG_VERSION"));
    let findings: Vec<&Finding> = match d {
        Some(d) => d.findings.iter().collect(),
        None => s.findings.iter().collect(),
    };
    let _ = writeln!(o, "## Summary\n");
    match d {
        Some(d) => {
            let _ = writeln!(o, "{}\n", d.summary);
            for n in &d.next {
                let _ = writeln!(o, "- {n}");
            }
            if !d.next.is_empty() {
                o.push('\n');
            }
        }
        None => {
            let _ = writeln!(o, "{}\n", if findings.is_empty() { "No problems found.".to_string() } else { format!("{} finding(s), listed below.", findings.len()) });
        }
    }
    let _ = writeln!(o, "## System\n\n| | |\n|---|---|");
    let mut row = |k: &str, v: String| {
        let _ = writeln!(o, "| {k} | {} |", cell(&v));
    };
    row("Distribution", format!("{} {}", s.os.name, s.os.version.clone().unwrap_or_default()));
    row("Kernel", s.os.kernel.clone());
    row("Desktop", format!("{} ({})", s.os.desktop.clone().unwrap_or_else(|| "unknown".into()), s.os.session.clone().unwrap_or_else(|| "unknown".into())));
    row("CPU", format!("{} ({} cores, {} threads)", s.cpu.model, s.cpu.cores, s.cpu.threads));
    row("Memory", format!("{} total, swap {}", gb(s.memory.total), gb(s.memory.swap_total)));
    for g in &s.gpus {
        row("GPU", format!("{} ({}), driver {} {}", g.name, g.vendor, g.driver.clone().unwrap_or_else(|| "none".into()), g.driver_version.clone().unwrap_or_default()));
    }
    let p = &s.vulkan.probe;
    row(
        "Vulkan",
        format!(
            "{}{}; 64-bit loader {}, 32-bit loader {}",
            p.status,
            p.devices.first().map(|d| format!(", {} {} ({})", d.name, d.api_version, d.driver_info.clone().unwrap_or_else(|| d.driver_version.clone()))).unwrap_or_default(),
            if s.vulkan.loader64.is_some() { "yes" } else { "no" },
            if s.vulkan.loader32.is_some() { "yes" } else { "no" }
        ),
    );
    if let Some(gl) = &s.opengl {
        row("OpenGL", format!("{} ({})", gl.version.clone().unwrap_or_default(), gl.renderer.clone().unwrap_or_default()));
    }
    for i in &s.steam.installs {
        row("Steam", format!("{} install{}", i.kind, i.client_build.as_ref().map(|b| format!(", client build {b}")).unwrap_or_default()));
        row("Proton installed", i.proton.iter().chain(&i.custom_tools).map(|t| format!("{} ({})", t.name, t.version.clone().unwrap_or_default())).collect::<Vec<_>>().join(", "));
        row("Runtimes", i.runtimes.iter().map(|t| t.name.clone()).collect::<Vec<_>>().join(", "));
    }
    if let Some(d) = d {
        let _ = writeln!(o, "\n## Game\n\n| | |\n|---|---|");
        let _ = writeln!(o, "| Name | {} |\n| App ID | {} |\n| Compatibility | {} |", cell(&d.game), d.appid, cell(&d.compat));
        let _ = writeln!(o, "| Launch options | {} |\n| Proton logging | {} |", cell(d.logging.launch_options.as_deref().unwrap_or("(none)")), if d.logging.proton_log { "on" } else { "off" });
        if !d.sessions.is_empty() {
            let _ = writeln!(o, "\n### Recent launches\n");
            for se in d.sessions.iter().rev().take(5) {
                let _ = writeln!(o, "- {}: {}", se.start, se.seconds.map_or("still running or log cut off".into(), |x| format!("ran {x} s")));
            }
        }
    }
    let _ = writeln!(o, "\n## Findings\n");
    if findings.is_empty() {
        let _ = writeln!(o, "None.");
    }
    for (i, f) in findings.iter().enumerate() {
        let _ = writeln!(o, "### {}. {}\n\n**{}**, {}. {}\n", i + 1, f.title, sev(f), conf(f), f.explanation);
        if !f.evidence.is_empty() {
            let _ = writeln!(o, "Evidence:\n");
            for e in &f.evidence {
                let _ = writeln!(o, "- `{}` ({})", e.fact.replace('`', "'"), e.source);
            }
            o.push('\n');
        }
        for x in &f.fixes {
            let _ = writeln!(o, "Fix: **{}**\n", x.title);
            for st in &x.steps {
                let _ = writeln!(o, "- {st}");
            }
            if !x.commands.is_empty() {
                let _ = writeln!(o, "\n```\n{}\n```", x.commands.join("\n"));
            }
            o.push('\n');
        }
    }
    if let (Some(d), true) = (d, logs) {
        for l in &d.logs {
            let _ = writeln!(o, "## Log: {}\n\n{} lines, {} unrecognised error lines.{}\n", l.source, l.lines, l.unknown_errors, if l.truncated { " Only the first 256 MB were read." } else { "" });
            if !l.noise.is_empty() {
                let _ = writeln!(o, "Harmless messages: {}\n", l.noise.iter().map(|n| format!("{} ({})", n.title, n.count)).collect::<Vec<_>>().join(", "));
            }
            if !l.excerpt.is_empty() {
                let _ = writeln!(o, "```");
                for x in l.excerpt.iter().take(60) {
                    let _ = writeln!(o, "{:>6}: {}", x.n, x.text.replace("```", "'''"));
                }
                let _ = writeln!(o, "```\n");
            }
        }
    }
    (title, o)
}

fn bounded_replace(text: &str, needle: &str, with: &str, word: bool) -> (String, usize) {
    if needle.len() < 2 {
        return (text.to_string(), 0);
    }
    let mut out = String::with_capacity(text.len());
    let mut count = 0;
    let mut rest = text;
    while let Some(i) = rest.find(needle) {
        let before = rest[..i].chars().next_back().or_else(|| out.chars().next_back());
        let after = rest[i + needle.len()..].chars().next();
        let edge = |c: Option<char>| c.is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
        let ok = edge(after) && (!word || edge(before));
        out.push_str(&rest[..i]);
        if ok {
            out.push_str(with);
            count += 1;
        } else {
            out.push_str(needle);
        }
        rest = &rest[i + needle.len()..];
    }
    out.push_str(rest);
    (out, count)
}

fn is_ipv4(t: &str) -> bool {
    let p: Vec<&str> = t.split('.').collect();
    p.len() == 4 && p.iter().all(|x| !x.is_empty() && x.len() <= 3 && x.bytes().all(|b| b.is_ascii_digit()) && x.parse::<u16>().is_ok_and(|v| v <= 255) && (x.len() == 1 || !x.starts_with('0'))) && p[0] != "0" && !p.iter().all(|x| x.len() == 1)
}

fn is_mac(t: &str) -> bool {
    t.len() == 17 && t.split(':').count() == 6 && t.split(':').all(|x| x.len() == 2 && x.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn is_email(t: &str) -> bool {
    let Some((a, b)) = t.split_once('@') else { return false };
    !a.is_empty() && b.contains('.') && !b.starts_with('.') && !b.ends_with('.') && b.chars().all(|c| c.is_alphanumeric() || c == '.' || c == '-')
}

const SECRET_KEYS: &[&str] = &["token", "access_token", "refresh_token", "key", "apikey", "api_key", "password", "passwd", "secret", "auth", "session", "sessionid", "steamloginsecure"];

fn token_kind(t: &str) -> Option<(&'static str, String)> {
    let t = t.trim_matches(|c: char| c == '.' || c == ':' || c == '-');
    if is_email(t) {
        return Some(("email address", "<email>".into()));
    }
    if is_mac(t) {
        return Some(("hardware address", "<mac>".into()));
    }
    if is_ipv4(t) {
        return Some(("IP address", "<ip>".into()));
    }
    if t.len() == 17 && t.starts_with("7656119") && t.bytes().all(|b| b.is_ascii_digit()) {
        return Some(("Steam ID", "<steam-id>".into()));
    }
    if let Some((k, v)) = t.split_once('=') {
        if SECRET_KEYS.contains(&k.to_lowercase().as_str()) && !v.is_empty() {
            return Some(("secret value", format!("{k}=<redacted>")));
        }
    }
    let alnum = t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if t.len() >= 32 && alnum && t.bytes().any(|b| b.is_ascii_digit()) && t.bytes().any(|b| b.is_ascii_alphabetic()) {
        return Some(("token-like string", "<secret>".into()));
    }
    None
}

pub fn redact(text: &str, accounts: &[String]) -> (String, Vec<Redaction>) {
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut t = text.to_string();
    let h = home().display().to_string();
    if h.len() > 1 {
        let (n, c) = bounded_replace(&t, &h, "~", false);
        t = n;
        *counts.entry("home folder").or_default() += c;
    }
    let user = std::env::var("USER").ok().or_else(|| home().file_name().map(|n| n.to_string_lossy().into_owned()));
    if let Some(u) = user.filter(|u| u.len() >= 3) {
        let (n, c) = bounded_replace(&t, &u, "<user>", true);
        t = n;
        *counts.entry("user name").or_default() += c;
    }
    if let Some(hn) = fs::read_to_string("/proc/sys/kernel/hostname").ok().map(|s| s.trim().to_string()).filter(|s| s.len() >= 3) {
        let (n, c) = bounded_replace(&t, &hn, "<host>", true);
        t = n;
        *counts.entry("computer name").or_default() += c;
    }
    for a in accounts.iter().filter(|a| a.len() >= 4) {
        let (n, c) = bounded_replace(&t, a, "<steam-account>", true);
        t = n;
        *counts.entry("Steam account").or_default() += c;
    }
    let keep = |c: char| c.is_ascii_alphanumeric() || "@._%+-:=".contains(c);
    let mut out = String::with_capacity(t.len());
    let mut tok = String::new();
    let flush = |tok: &mut String, out: &mut String, counts: &mut BTreeMap<&'static str, usize>| {
        match token_kind(tok) {
            Some((k, r)) => {
                *counts.entry(k).or_default() += 1;
                out.push_str(&r);
            }
            None => out.push_str(tok),
        }
        tok.clear();
    };
    for c in t.chars() {
        if keep(c) {
            tok.push(c);
        } else {
            flush(&mut tok, &mut out, &mut counts);
            out.push(c);
        }
    }
    flush(&mut tok, &mut out, &mut counts);
    (out, counts.into_iter().filter(|(_, c)| *c > 0).map(|(k, c)| Redaction { kind: k.into(), count: c }).collect())
}

pub fn accounts(s: &Snapshot) -> Vec<String> {
    s.steam.installs.iter().flat_map(|i| fs::read_dir(i.root.join("userdata")).into_iter().flatten().flatten()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.bytes().all(|b| b.is_ascii_digit())).collect()
}

pub fn build(s: &Snapshot, d: Option<&Diagnosis>) -> Report {
    let st = store::settings();
    let (title, text) = markdown(s, d, st.report_logs);
    if !st.redact {
        return Report { title, text, redacted: false, redactions: vec![] };
    }
    let (text, redactions) = redact(&text, &accounts(s));
    Report { title, text, redacted: true, redactions }
}

pub const SUPPORT_EMAIL: Option<&str> = option_env!("PD_SUPPORT_EMAIL");

pub fn support_email() -> Option<&'static str> {
    SUPPORT_EMAIL.map(str::trim).filter(|e| e.contains('@'))
}

#[derive(serde::Deserialize)]
pub struct Bug {
    pub kind: String,
    pub what: String,
    pub tried: String,
    pub contact: String,
    pub diagnosis: Option<String>,
    pub system: bool,
    pub errors: Vec<String>,
}

pub fn bug(s: &Snapshot, b: &Bug, d: Option<&Diagnosis>) -> Report {
    let st = store::settings();
    let (label, title) = match b.kind.as_str() {
        "app" => ("Bug in Proton Doctor", "Bug report".to_string()),
        "idea" => ("Idea", "Idea".to_string()),
        _ => ("Game problem", d.map_or("Game problem".into(), |d| format!("Game problem: {}", d.game))),
    };
    let mut t = format!("# {label}\n\nSent from Proton Doctor {} on {}.\n\n## What happened\n\n{}\n", env!("CARGO_PKG_VERSION"), date(store::now()), b.what.trim());
    if !b.tried.trim().is_empty() {
        t += &format!("\n## What I already tried\n\n{}\n", b.tried.trim());
    }
    if b.kind == "app" && !b.errors.is_empty() {
        t += "\n## Recent errors in Proton Doctor\n\n";
        for e in b.errors.iter().take(20) {
            t += &format!("- {}\n", e.replace('\n', " "));
        }
    }
    if b.system || d.is_some() {
        let (_, details) = markdown(s, d, st.report_logs && d.is_some());
        t += &format!("\n---\n\n{details}");
    }
    let (mut text, redactions) = if st.redact { redact(&t, &accounts(s)) } else { (t, vec![]) };
    if !b.contact.trim().is_empty() {
        text = text.replacen("\n\n## What happened", &format!("\n\nContact: {}\n\n## What happened", b.contact.trim().replace('\n', " ")), 1);
    }
    Report { title, text, redacted: st.redact, redactions }
}

pub fn shorten_for_mail(text: &str, saved: Option<&str>) -> String {
    const MAX: usize = 6000;
    if text.len() <= MAX {
        return text.into();
    }
    let cut = text.char_indices().map(|(i, _)| i).take_while(|i| *i <= MAX).last().unwrap_or(0);
    let home = home().display().to_string();
    let note = saved.map_or("The rest did not fit in an email.".into(), |p| format!("The full report did not fit in an email. It is saved at {} and should be attached.", p.replacen(&home, "~", 1)));
    format!("{}\n\n[…] {note}", &text[..cut])
}

#[derive(Serialize, serde::Deserialize, Clone)]
pub struct Saved {
    pub path: String,
    pub title: String,
    pub at: u64,
}

pub fn save(title: &str, text: &str) -> Result<Saved, String> {
    let docs = home().join("Documents");
    let dir = if docs.is_dir() { docs.join("Proton Doctor") } else { store::dir().join("reports") };
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    let safe: String = title.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect::<String>().split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    let now = store::now();
    let mut path = dir.join(format!("proton-doctor-{safe}-{}.md", date_name(now)));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("proton-doctor-{safe}-{}-{n}.md", date_name(now)));
        n += 1;
    }
    fs::write(&path, text).map_err(|e| format!("Could not write the report: {e}"))?;
    let saved = Saved { path: path.display().to_string(), title: title.into(), at: now };
    let mut all: Vec<Saved> = store::load("reports.json");
    all.insert(0, saved.clone());
    all.truncate(100);
    store::save("reports.json", &all)?;
    Ok(saved)
}

pub fn saved() -> Vec<Saved> {
    store::load::<Vec<Saved>>("reports.json").into_iter().filter(|s| std::path::Path::new(&s.path).exists()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_identifying_text() {
        let (t, r) = redact("mail bob@example.com from 192.168.1.20 mac aa:bb:cc:dd:ee:ff id 76561198000000000 token=abc123 path userdata/12345678/config hash 0123456789abcdef0123456789abcdefXYZ version 1.4.351 and 11.0-100", &["12345678".into()]);
        assert!(t.contains("<email>") && t.contains("<ip>") && t.contains("<mac>") && t.contains("<steam-id>") && t.contains("token=<redacted>"));
        assert!(t.contains("userdata/<steam-account>/") && t.contains("<secret>"));
        assert!(t.contains("1.4.351") && t.contains("11.0-100"));
        assert!(r.len() >= 6);
        assert_eq!(date(86400 * 365), "1971-01-01 00:00 UTC");
    }
}
