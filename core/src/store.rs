use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::SystemTime,
};

pub fn dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| crate::system::home().join(".local/share"))
        .join("proton-doctor")
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn new_id() -> String {
    static N: AtomicU32 = AtomicU32::new(0);
    let ns = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    format!("{:x}{:03x}", ns / 1000, N.fetch_add(1, Ordering::Relaxed) & 0xfff)
}

pub fn load<T: DeserializeOwned + Default>(name: &str) -> T {
    fs::read_to_string(dir().join(name)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn write_atomic(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    let tmp = path.with_extension("pd-tmp");
    fs::write(&tmp, data)?;
    if let Ok(meta) = fs::metadata(path) {
        let _ = fs::set_permissions(&tmp, meta.permissions());
    }
    fs::rename(&tmp, path)
}

pub fn save<T: Serialize>(name: &str, v: &T) -> Result<(), String> {
    let data = serde_json::to_vec(v).map_err(|e| e.to_string())?;
    write_atomic(&dir().join(name), &data).map_err(|e| format!("Could not save {name}: {e}"))
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub redact: bool,
    pub report_logs: bool,
    pub read_console: bool,
    pub history_limit: usize,
    pub perf_interval_ms: u32,
    pub online: bool,
    pub watch: bool,
    pub notify: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { redact: true, report_logs: true, read_console: true, history_limit: 50, perf_interval_ms: 1500, online: false, watch: true, notify: true }
    }
}

pub fn settings() -> Settings {
    load("settings.json")
}
