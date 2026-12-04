use pd_core::{cleanup, cmd, diagnose, logs, online, perf, repair, report, steam, store, watch};
use std::{path::PathBuf, sync::Mutex};
use tauri::{http::Response, Manager};

#[derive(Default)]
struct ArtCache(Mutex<Vec<PathBuf>>);

#[derive(Default)]
struct Live(Mutex<Vec<watch::Event>>);

type R<T> = Result<T, String>;

fn exe() -> R<PathBuf> {
    std::env::current_exe().map_err(|e| e.to_string())
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

fn roots() -> Vec<PathBuf> {
    steam::detect().installs.into_iter().map(|i| i.root).collect()
}

#[tauri::command]
async fn scan(app: tauri::AppHandle) -> R<pd_core::Snapshot> {
    let exe = exe()?;
    let snap = blocking(move || Ok(pd_core::collect(&exe))).await?;
    *app.state::<ArtCache>().0.lock().unwrap() = snap.steam.installs.iter().map(|i| i.root.join("appcache/librarycache")).collect();
    Ok(snap)
}

#[tauri::command]
async fn diagnose(appid: u32) -> R<diagnose::Diagnosis> {
    let exe = exe()?;
    blocking(move || diagnose::diagnose(&pd_core::collect(&exe), appid)).await
}

#[tauri::command]
fn diagnoses() -> Vec<diagnose::Diagnosis> {
    diagnose::history()
}

#[tauri::command]
fn history_clear() -> R<()> {
    store::save("diagnoses.json", &Vec::<diagnose::Diagnosis>::new())
}

#[tauri::command]
async fn log_list() -> R<Vec<logs::LogFile>> {
    blocking(|| Ok(logs::list(&roots()))).await
}

#[tauri::command]
async fn log_analyze(path: String) -> R<logs::LogReport> {
    blocking(move || {
        let file = logs::list(&roots()).into_iter().find(|l| l.path == path).ok_or("That file is not one of the logs Proton Doctor found. Use Import to open other files.")?;
        logs::analyze_file(std::path::Path::new(&file.path), &file.kind, file.appid, &logs::packs().0)
    })
    .await
}

#[tauri::command]
async fn log_import(name: String, text: String) -> R<logs::LogReport> {
    blocking(move || {
        let r = logs::analyze(&format!("{name} (imported)"), "imported", text.lines().map(String::from), None, &logs::packs().0);
        Ok(logs::LogReport { bytes: text.len() as u64, ..r })
    })
    .await
}

#[tauri::command]
async fn repair_plan(kind: String, appid: u32) -> R<repair::Plan> {
    blocking(move || repair::plan(&kind, appid)).await
}

#[tauri::command]
async fn repair_apply(plan: repair::Plan) -> R<repair::Record> {
    blocking(move || repair::apply(&plan)).await
}

#[tauri::command]
async fn repair_undo(id: String) -> R<repair::Record> {
    blocking(move || repair::undo(&id)).await
}

#[tauri::command]
fn repairs() -> Vec<repair::Record> {
    repair::history()
}

#[tauri::command]
async fn report_build(diagnosis: Option<String>) -> R<report::Report> {
    let exe = exe()?;
    blocking(move || {
        let d = match diagnosis {
            Some(id) => Some(diagnose::history().into_iter().find(|d| d.id == id).ok_or("That diagnosis is no longer in the history.")?),
            None => None,
        };
        Ok(report::build(&pd_core::collect(&exe), d.as_ref()))
    })
    .await
}

#[tauri::command]
fn report_save(title: String, text: String) -> R<report::Saved> {
    report::save(&title, &text)
}

#[tauri::command]
fn reports() -> Vec<report::Saved> {
    report::saved()
}

#[tauri::command]
async fn perf_sample() -> R<perf::Sample> {
    blocking(|| Ok(perf::sample())).await
}

#[tauri::command]
async fn mango_status() -> R<perf::MangoStatus> {
    blocking(|| Ok(perf::mango_status())).await
}

#[tauri::command]
async fn mango_analyze(path: String) -> R<perf::FrameReport> {
    blocking(move || perf::analyze_recording(&path)).await
}

#[tauri::command]
async fn mango_import(name: String, text: String) -> R<perf::FrameReport> {
    blocking(move || perf::analyze_mangohud(&name, &text)).await
}

#[tauri::command]
fn settings() -> store::Settings {
    store::settings()
}

#[tauri::command]
fn settings_save(settings: store::Settings) -> R<store::Settings> {
    let s = store::Settings { history_limit: settings.history_limit.clamp(5, 500), perf_interval_ms: settings.perf_interval_ms.clamp(500, 10000), ..settings };
    store::save("settings.json", &s)?;
    Ok(s)
}

#[tauri::command]
fn rule_packs() -> Vec<logs::PackInfo> {
    logs::packs().1
}

#[tauri::command]
fn rule_import(name: String, text: String) -> R<Vec<logs::PackInfo>> {
    logs::parse_pack(&text)?;
    let stem: String = name.trim_end_matches(".json").chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    if stem.is_empty() {
        return Err("The file needs a name.".into());
    }
    store::write_atomic(&logs::rules_dir().join(format!("{stem}.json")), text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(logs::packs().1)
}

#[tauri::command]
fn rule_remove(file: String) -> R<Vec<logs::PackInfo>> {
    let p = PathBuf::from(&file);
    if p.parent() != Some(logs::rules_dir().as_path()) {
        return Err("Only imported rule packs can be removed.".into());
    }
    std::fs::remove_file(&p).map_err(|e| e.to_string())?;
    Ok(logs::packs().1)
}

#[tauri::command]
fn data_dir() -> String {
    store::dir().display().to_string()
}

#[tauri::command]
async fn diagnose_other(key: String) -> R<diagnose::Diagnosis> {
    let exe = exe()?;
    blocking(move || diagnose::diagnose_other(&pd_core::collect(&exe), &key)).await
}

#[tauri::command]
async fn launch_opts(appid: u32) -> R<Vec<repair::OptState>> {
    blocking(move || repair::options(appid)).await
}

#[tauri::command]
async fn followups() -> R<Vec<repair::Followup>> {
    blocking(|| Ok(repair::followups())).await
}

#[tauri::command]
async fn cleanup_scan() -> R<Vec<cleanup::Item>> {
    blocking(|| Ok(cleanup::scan(&steam::detect()))).await
}

#[tauri::command]
async fn cleanup_trash(paths: Vec<String>) -> R<Vec<cleanup::Moved>> {
    blocking(move || Ok(cleanup::remove(&steam::detect(), &paths))).await
}

#[tauri::command]
async fn protondb(appid: u32) -> R<online::ProtonDb> {
    blocking(move || online::protondb(appid)).await
}

#[tauri::command]
fn open_link(kind: String, appid: Option<u32>) -> R<()> {
    let id = appid.unwrap_or(0);
    let link = match kind.as_str() {
        "protondb" if id > 0 => cmd::Link::ProtonDb(id),
        "store" if id > 0 => cmd::Link::Store(id),
        "reddit" => cmd::Link::Reddit,
        "steamforum" => cmd::Link::SteamForum,
        _ => return Err("Unknown link".into()),
    };
    cmd::open(link)
}

#[tauri::command]
fn live(app: tauri::AppHandle, since: u64) -> Vec<watch::Event> {
    app.state::<Live>().0.lock().unwrap().iter().filter(|e| e.seq > since).cloned().collect()
}

#[tauri::command]
fn support() -> serde_json::Value {
    serde_json::json!({ "email": report::support_email(), "version": env!("CARGO_PKG_VERSION") })
}

#[tauri::command]
async fn bug_build(bug: report::Bug) -> R<report::Report> {
    let exe = exe()?;
    blocking(move || {
        let d = match &bug.diagnosis {
            Some(id) => diagnose::history().into_iter().find(|d| &d.id == id),
            None => None,
        };
        Ok(report::bug(&pd_core::collect(&exe), &bug, d.as_ref()))
    })
    .await
}

#[tauri::command]
fn bug_email(title: String, text: String) -> R<Option<String>> {
    let to = report::support_email().ok_or("This build of Proton Doctor has no support email address.")?;
    let saved = if text.len() > 6000 { Some(report::save(&title, &text)?.path) } else { None };
    let body = report::shorten_for_mail(&text, saved.as_deref());
    cmd::open(cmd::Link::Mail { to, subject: &format!("[Proton Doctor] {title}"), body: &body })?;
    Ok(saved)
}

fn watcher(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let mut w = watch::Watcher::default();
        let mut patterns = logs::packs().0;
        let mut n = 0u32;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let st = store::settings();
            if !st.watch {
                w = watch::Watcher::default();
                continue;
            }
            n += 1;
            if n % 60 == 0 {
                patterns = logs::packs().0;
            }
            let events = w.tick(&steam::roots(), &patterns);
            if events.is_empty() {
                continue;
            }
            for e in &events {
                if st.notify && (e.kind == "short" || (e.kind == "finding" && e.severity == "critical")) {
                    let name = steam::detect().installs.into_iter().flat_map(|i| i.games).find(|g| g.appid == e.appid).map_or(format!("App {}", e.appid), |g| g.name);
                    cmd::notify(&format!("{name}: {}", e.title), &e.text);
                }
            }
            let live = app.state::<Live>();
            let mut l = live.0.lock().unwrap();
            l.extend(events);
            let extra = l.len().saturating_sub(50);
            l.drain(..extra);
        }
    });
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--probe-vulkan") => return println!("{}", serde_json::to_string(&pd_core::vulkan::probe()).unwrap()),
        Some("--scan") => return println!("{}", serde_json::to_string_pretty(&pd_core::collect(&exe().expect("no executable path"))).unwrap()),
        Some("--cleanup") => return println!("{}", serde_json::to_string_pretty(&cleanup::scan(&steam::detect())).unwrap()),
        Some("--followups") => return println!("{}", serde_json::to_string_pretty(&repair::followups()).unwrap()),
        Some("--diagnose") => {
            let id = std::env::args().nth(2).and_then(|a| a.parse().ok()).expect("usage: proton-doctor --diagnose <appid>");
            match diagnose::diagnose(&pd_core::collect(&exe().expect("no executable path")), id) {
                Ok(d) => println!("{}", serde_json::to_string_pretty(&d).unwrap()),
                Err(e) => eprintln!("{e}"),
            }
            return;
        }
        _ => {}
    }
    if std::path::Path::new("/sys/module/nvidia").exists() && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    tauri::Builder::default()
        .manage(ArtCache::default())
        .manage(Live::default())
        .setup(|app| {
            watcher(app.handle().clone());
            Ok(())
        })
        .register_uri_scheme_protocol("cover", |ctx, req| {
            let dirs = ctx.app_handle().state::<ArtCache>().0.lock().unwrap().clone();
            let file = req.uri().path().trim_matches('/').parse().ok().and_then(|id| steam::cover(&dirs, id));
            match file.and_then(|f| std::fs::read(f).ok()) {
                Some(b) => Response::builder().header("Content-Type", "image/jpeg").header("Cache-Control", "max-age=3600").body(b).unwrap(),
                None => Response::builder().status(404).body(Vec::new()).unwrap(),
            }
        })
        .invoke_handler(tauri::generate_handler![
            scan, diagnose, diagnoses, history_clear, log_list, log_analyze, log_import, repair_plan, repair_apply, repair_undo, repairs, report_build, report_save, reports, perf_sample, mango_status, mango_analyze, mango_import, settings, settings_save, rule_packs, rule_import, rule_remove, data_dir, diagnose_other, launch_opts, followups, cleanup_scan, cleanup_trash, protondb, open_link, live, support, bug_build, bug_email
        ])
        .run(tauri::generate_context!())
        .expect("failed to start Proton Doctor");
}
