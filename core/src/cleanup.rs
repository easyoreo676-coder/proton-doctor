use crate::{steam::Steam, system::home};
use serde::Serialize;
use std::{
    collections::HashSet,
    fs,
    io::Write,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

#[derive(Serialize, Clone)]
pub struct Item {
    pub path: String,
    pub kind: &'static str,
    pub appid: Option<u32>,
    pub bytes: u64,
    pub saves: bool,
    pub modified: Option<u64>,
}

#[derive(Serialize)]
pub struct Moved {
    pub path: String,
    pub ok: bool,
    pub error: Option<String>,
}

fn usage(p: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![p.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let Ok(m) = e.path().symlink_metadata() else { continue };
            total += m.blocks() * 512;
            if m.is_dir() {
                stack.push(e.path());
            }
        }
    }
    total
}

fn has_saves(prefix: &Path) -> bool {
    let user = prefix.join("pfx/drive_c/users/steamuser");
    let skip = ["microsoft", "temp", "packages", "openvr"];
    let mut stack: Vec<PathBuf> = ["Documents", "Saved Games", "AppData/Roaming", "AppData/Local", "AppData/LocalLow"].iter().map(|d| user.join(d)).collect();
    let mut seen = 0;
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            seen += 1;
            if seen > 5000 {
                return true;
            }
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                if !skip.contains(&e.file_name().to_string_lossy().to_lowercase().as_str()) {
                    stack.push(e.path());
                }
            } else if t.is_file() {
                return true;
            }
        }
    }
    false
}

pub fn scan(steam: &Steam) -> Vec<Item> {
    let installed: HashSet<u32> = steam.installs.iter().flat_map(|i| i.games.iter().map(|g| g.appid).chain(i.proton.iter().chain(&i.runtimes).filter_map(|t| t.appid))).collect();
    let libs: Vec<PathBuf> = steam.installs.iter().flat_map(|i| i.libraries.iter().map(|l| l.path.clone())).collect();
    let mut out = Vec::new();
    for lib in libs {
        for (sub, kind) in [("compatdata", "prefix"), ("shadercache", "shader")] {
            for e in fs::read_dir(lib.join("steamapps").join(sub)).into_iter().flatten().flatten() {
                let p = e.path();
                if !e.file_type().is_ok_and(|t| t.is_dir()) {
                    continue;
                }
                let name = e.file_name().to_string_lossy().into_owned();
                let (kind, appid) = if let Some((id, _)) = name.split_once(".pd-backup-") {
                    ("backup", id.parse().ok())
                } else {
                    match name.parse::<u32>() {
                        Ok(id) if id != 0 && id < 1 << 31 && !installed.contains(&id) => (kind, Some(id)),
                        _ => continue,
                    }
                };
                out.push(Item {
                    saves: kind != "shader" && sub == "compatdata" && has_saves(&p),
                    bytes: usage(&p),
                    modified: crate::logs::mtime(&p),
                    path: p.display().to_string(),
                    kind,
                    appid,
                });
            }
        }
    }
    out.retain(|i| i.bytes > 0);
    out.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    out
}

fn encode(p: &str) -> String {
    p.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn local_time() -> String {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec)
    }
}

fn trash_dir(p: &Path) -> Result<PathBuf, String> {
    let dev = fs::metadata(p).map_err(|e| e.to_string())?.dev();
    let home_trash = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home().join(".local/share")).join("Trash");
    let home_dev = home_trash.ancestors().find_map(|a| fs::metadata(a).ok()).map(|m| m.dev());
    if home_dev == Some(dev) {
        return Ok(home_trash);
    }
    let mut top = p.to_path_buf();
    while let Some(parent) = top.parent() {
        if fs::metadata(parent).map(|m| m.dev()).ok() != Some(dev) {
            break;
        }
        top = parent.to_path_buf();
    }
    Ok(top.join(format!(".Trash-{}", unsafe { libc::getuid() })))
}

pub fn trash(p: &Path) -> Result<PathBuf, String> {
    let dir = trash_dir(p)?;
    let (files, info) = (dir.join("files"), dir.join("info"));
    for d in [&dir, &files, &info] {
        if !d.exists() {
            fs::create_dir_all(d).map_err(|e| format!("Could not create {}: {e}", d.display()))?;
            let _ = fs::set_permissions(d, std::os::unix::fs::PermissionsExt::from_mode(0o700));
        }
    }
    let base = p.file_name().ok_or("Not a folder")?.to_string_lossy().into_owned();
    for n in 1..1000 {
        let name = if n == 1 { base.clone() } else { format!("{base}.{n}") };
        let ti = info.join(format!("{name}.trashinfo"));
        let Ok(mut f) = fs::OpenOptions::new().write(true).create_new(true).open(&ti) else { continue };
        let dst = files.join(&name);
        if dst.exists() {
            let _ = fs::remove_file(&ti);
            continue;
        }
        f.write_all(format!("[Trash Info]\nPath={}\nDeletionDate={}\n", encode(&p.display().to_string()), local_time()).as_bytes()).map_err(|e| e.to_string())?;
        return match fs::rename(p, &dst) {
            Ok(()) => Ok(dst),
            Err(e) => {
                let _ = fs::remove_file(&ti);
                Err(format!("Could not move it to the Trash: {e}"))
            }
        };
    }
    Err("The Trash has too many items with this name.".into())
}

pub fn remove(steam: &Steam, paths: &[String]) -> Vec<Moved> {
    let known: HashSet<String> = scan(steam).into_iter().map(|i| i.path).collect();
    paths
        .iter()
        .map(|p| {
            let r = if known.contains(p) { trash(Path::new(p)).map(|_| ()) } else { Err("This folder is no longer on the list. Scan again.".into()) };
            Moved { path: p.clone(), ok: r.is_ok(), error: r.err() }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trashes_into_spec_layout() {
        let base = std::env::temp_dir().join(format!("pd-trash-{}", std::process::id()));
        let item = base.join("12345");
        fs::create_dir_all(item.join("pfx")).unwrap();
        std::env::set_var("XDG_DATA_HOME", base.join("data"));
        let dst = trash(&item).unwrap();
        assert!(dst.ends_with("Trash/files/12345") && dst.join("pfx").is_dir() && !item.exists());
        let info = fs::read_to_string(base.join("data/Trash/info/12345.trashinfo")).unwrap();
        assert!(info.starts_with("[Trash Info]\nPath=/") && info.contains("DeletionDate="));
        fs::remove_dir_all(base).unwrap();
    }
}
