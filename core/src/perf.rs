use crate::{
    cmd::{self, Outcome, Program},
    repair::mangohud_dir,
    system::read,
};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Serialize)]
pub struct GpuSample {
    pub name: String,
    pub util: Option<f32>,
    pub temp: Option<f32>,
    pub vram_used: Option<u64>,
    pub vram_total: Option<u64>,
    pub clock: Option<u32>,
    pub clock_max: Option<u32>,
    pub power: Option<f32>,
}

#[derive(Serialize, Default)]
pub struct Pressure {
    pub cpu: Option<f32>,
    pub memory: Option<f32>,
    pub io: Option<f32>,
}

#[derive(Serialize)]
pub struct Sample {
    pub at: u64,
    pub cpu: Option<f32>,
    pub cores: Vec<f32>,
    pub mhz: Option<u32>,
    pub max_mhz: Option<u32>,
    pub cpu_temp: Option<f32>,
    pub governor: Option<String>,
    pub mem_used: u64,
    pub mem_total: u64,
    pub swap_used: u64,
    pub pressure: Pressure,
    pub gpus: Vec<GpuSample>,
}

static PREV: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());

fn cpu_times() -> Vec<(u64, u64)> {
    read("/proc/stat")
        .unwrap_or_default()
        .lines()
        .take_while(|l| l.starts_with("cpu"))
        .map(|l| {
            let v: Vec<u64> = l.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
            let idle = v.get(3).copied().unwrap_or(0) + v.get(4).copied().unwrap_or(0);
            (idle, v.iter().take(8).sum())
        })
        .collect()
}

fn psi(kind: &str) -> Option<f32> {
    read(format!("/proc/pressure/{kind}"))?.lines().next()?.split_whitespace().find_map(|t| t.strip_prefix("avg10="))?.parse().ok()
}

fn hwmon_temp(names: &[&str]) -> Option<f32> {
    fs::read_dir("/sys/class/hwmon").ok()?.flatten().find_map(|e| {
        let p = e.path();
        let n = read(p.join("name"))?;
        names.contains(&n.as_str()).then(|| read(p.join("temp1_input"))?.parse::<f32>().ok().map(|v| v / 1000.0)).flatten()
    })
}

fn amd_gpus() -> Vec<GpuSample> {
    fs::read_dir("/sys/class/drm")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.starts_with("card") && !n.contains('-')
        })
        .filter_map(|e| {
            let d = e.path().join("device");
            let util = read(d.join("gpu_busy_percent"))?.parse::<f32>().ok();
            let hw = fs::read_dir(d.join("hwmon")).ok()?.flatten().next().map(|h| h.path());
            let sclk = read(d.join("pp_dpm_sclk")).unwrap_or_default();
            let mhz = |l: &str| l.split_whitespace().nth(1).and_then(|v| v.trim_end_matches("Mhz").trim_end_matches("MHz").parse::<u32>().ok());
            Some(GpuSample {
                name: "AMD GPU".into(),
                util,
                temp: hw.as_ref().and_then(|h| read(h.join("temp1_input"))).and_then(|v| v.parse::<f32>().ok()).map(|v| v / 1000.0),
                vram_used: read(d.join("mem_info_vram_used")).and_then(|v| v.parse().ok()),
                vram_total: read(d.join("mem_info_vram_total")).and_then(|v| v.parse().ok()),
                clock: sclk.lines().find(|l| l.contains('*')).and_then(mhz),
                clock_max: sclk.lines().last().and_then(mhz),
                power: hw.and_then(|h| read(h.join("power1_average")).or_else(|| read(h.join("power1_input")))).and_then(|v| v.parse::<f32>().ok()).map(|v| v / 1e6),
            })
        })
        .collect()
}

fn nvidia_gpus() -> Vec<GpuSample> {
    if !Path::new("/sys/module/nvidia").exists() {
        return vec![];
    }
    let Outcome::Done { stdout, code: Some(0) } = cmd::run(Program::NvidiaSmi) else { return vec![] };
    stdout
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(',').map(str::trim).collect();
            if f.len() < 8 {
                return None;
            }
            let n = |i: usize| f[i].parse::<f32>().ok();
            Some(GpuSample {
                util: n(0),
                temp: n(1),
                vram_used: n(2).map(|v| (v as u64) << 20),
                vram_total: n(3).map(|v| (v as u64) << 20),
                clock: n(4).map(|v| v as u32),
                clock_max: n(5).map(|v| v as u32),
                power: n(6),
                name: f[7..].join(","),
            })
        })
        .collect()
}

pub fn sample() -> Sample {
    let now = cpu_times();
    let mut prev = PREV.lock().unwrap_or_else(|e| e.into_inner());
    let usage: Vec<f32> = now
        .iter()
        .zip(prev.iter())
        .map(|(n, p)| {
            let (di, dt) = (n.0.saturating_sub(p.0), n.1.saturating_sub(p.1));
            if dt == 0 {
                0.0
            } else {
                100.0 * (1.0 - di as f32 / dt as f32)
            }
        })
        .collect();
    let first = prev.is_empty();
    *prev = now;
    drop(prev);
    let freqs: Vec<u32> = fs::read_dir("/sys/devices/system/cpu")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| read(e.path().join("cpufreq/scaling_cur_freq"))?.parse::<u32>().ok())
        .collect();
    let mem = read("/proc/meminfo").unwrap_or_default();
    let kb = |k: &str| mem.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(':')).and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok()).map_or(0, |v| v * 1024);
    let mut gpus = nvidia_gpus();
    gpus.extend(amd_gpus());
    Sample {
        at: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64),
        cpu: (!first).then(|| usage.first().copied()).flatten(),
        cores: if first { vec![] } else { usage.into_iter().skip(1).collect() },
        mhz: (!freqs.is_empty()).then(|| freqs.iter().sum::<u32>() / freqs.len() as u32 / 1000),
        max_mhz: read("/sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq").and_then(|v| v.parse::<u32>().ok()).map(|v| v / 1000),
        cpu_temp: hwmon_temp(&["coretemp", "k10temp", "zenpower", "cpu_thermal"]),
        governor: read("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor"),
        mem_used: kb("MemTotal").saturating_sub(kb("MemAvailable")),
        mem_total: kb("MemTotal"),
        swap_used: kb("SwapTotal").saturating_sub(kb("SwapFree")),
        pressure: Pressure { cpu: psi("cpu"), memory: psi("memory"), io: psi("io") },
        gpus,
    }
}

pub fn mangohud_installed() -> Option<String> {
    cmd::which("mangohud").map(|p| p.display().to_string()).or_else(|| {
        ["/usr/lib/mangohud/libMangoHud.so", "/usr/lib64/mangohud/libMangoHud.so", "/usr/lib/x86_64-linux-gnu/mangohud/libMangoHud.so"].iter().find(|p| Path::new(p).exists()).map(|p| p.to_string())
    })
}

#[derive(Serialize)]
pub struct Recording {
    pub path: String,
    pub name: String,
    pub bytes: u64,
    pub modified: Option<u64>,
}

#[derive(Serialize)]
pub struct MangoStatus {
    pub installed: Option<String>,
    pub folder: String,
    pub recordings: Vec<Recording>,
}

pub fn recording_dirs() -> Vec<PathBuf> {
    vec![mangohud_dir(), crate::system::home().join("mangohud")]
}

pub fn mango_status() -> MangoStatus {
    let mut recordings: Vec<Recording> = recording_dirs()
        .iter()
        .flat_map(|d| fs::read_dir(d).into_iter().flatten().flatten())
        .filter(|e| e.path().extension().is_some_and(|x| x == "csv") && !e.file_name().to_string_lossy().ends_with("_summary.csv"))
        .map(|e| Recording { path: e.path().display().to_string(), name: e.file_name().to_string_lossy().into(), bytes: e.metadata().map_or(0, |m| m.len()), modified: crate::logs::mtime(&e.path()) })
        .collect();
    recordings.sort_by(|a, b| b.modified.cmp(&a.modified));
    MangoStatus { installed: mangohud_installed(), folder: mangohud_dir().display().to_string(), recordings }
}

#[derive(Serialize)]
pub struct Metric {
    pub label: String,
    pub value: String,
}

#[derive(Serialize)]
pub struct Note {
    pub kind: String,
    pub title: String,
    pub text: String,
}

#[derive(Serialize)]
pub struct FrameReport {
    pub source: String,
    pub system: Vec<Metric>,
    pub frames: usize,
    pub seconds: f32,
    pub metrics: Vec<Metric>,
    pub frametimes: Vec<f32>,
    pub notes: Vec<Note>,
}

fn pct(sorted: &[f32], q: f32) -> f32 {
    sorted[((sorted.len() - 1) as f32 * q).round() as usize]
}

pub fn analyze_mangohud(source: &str, text: &str) -> Result<FrameReport, String> {
    let lines: Vec<&str> = text.lines().collect();
    let hi = lines.iter().position(|l| l.split(',').any(|c| c.trim() == "frametime")).ok_or("This does not look like a MangoHud recording: no frametime column found.")?;
    let head: Vec<&str> = lines[hi].split(',').map(str::trim).collect();
    let col = |n: &str| head.iter().position(|h| *h == n);
    let ft_i = col("frametime").unwrap();
    let mut system = Vec::new();
    if hi >= 2 {
        for (k, v) in lines[hi - 2].split(',').zip(lines[hi - 1].split(',')) {
            let label = match k.trim() {
                "os" => "System",
                "cpu" => "CPU",
                "gpu" => "GPU",
                "ram" => "RAM",
                "kernel" => "Kernel",
                "driver" => "Driver",
                _ => continue,
            };
            if !v.trim().is_empty() {
                system.push(Metric { label: label.into(), value: v.trim().into() });
            }
        }
    }
    let rows: Vec<Vec<f32>> = lines[hi + 1..].iter().map(|l| l.split(',').map(|c| c.trim().parse::<f32>().unwrap_or(f32::NAN)).collect()).filter(|r: &Vec<f32>| r.get(ft_i).is_some_and(|v| v.is_finite() && *v > 0.0)).collect();
    if rows.len() < 30 {
        return Err("The recording has too few frames to analyse. Record for at least a few seconds.".into());
    }
    let ft: Vec<f32> = rows.iter().map(|r| r[ft_i]).collect();
    let mut sorted = ft.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let total_ms: f32 = ft.iter().sum();
    let secs = total_ms / 1000.0;
    let avg_fps = ft.len() as f32 / secs;
    let median = pct(&sorted, 0.5);
    let p99 = pct(&sorted, 0.99);
    let p999 = pct(&sorted, 0.999);
    let spike_limit = (median * 2.5).max(median + 8.0);
    let spikes = ft.iter().filter(|&&f| f > spike_limit).count();
    let per_min = spikes as f32 / (secs / 60.0).max(1.0 / 60.0);
    let avg = |n: &str| -> Option<f32> {
        let i = col(n)?;
        let v: Vec<f32> = rows.iter().filter_map(|r| r.get(i).copied()).filter(|v| v.is_finite()).collect();
        (!v.is_empty()).then(|| v.iter().sum::<f32>() / v.len() as f32)
    };
    let max = |n: &str| -> Option<f32> { let i = col(n)?; rows.iter().filter_map(|r| r.get(i).copied()).filter(|v| v.is_finite()).reduce(f32::max) };
    let first_last = |n: &str| -> Option<(f32, f32)> {
        let i = col(n)?;
        let v: Vec<f32> = rows.iter().filter_map(|r| r.get(i).copied()).filter(|v| v.is_finite()).collect();
        Some((*v.first()?, *v.last()?))
    };
    let mut metrics = vec![
        Metric { label: "Average FPS".into(), value: format!("{avg_fps:.0}") },
        Metric { label: "1% low".into(), value: format!("{:.0} FPS", 1000.0 / p99) },
        Metric { label: "0.1% low".into(), value: format!("{:.0} FPS", 1000.0 / p999) },
        Metric { label: "Median frame time".into(), value: format!("{median:.1} ms") },
        Metric { label: "Frame-time spikes".into(), value: format!("{spikes} ({per_min:.1} per minute)") },
    ];
    let (gpu, cpu) = (avg("gpu_load"), avg("cpu_load"));
    if let Some(g) = gpu {
        metrics.push(Metric { label: "Average GPU load".into(), value: format!("{g:.0}%") });
    }
    if let Some(c) = cpu {
        metrics.push(Metric { label: "Average CPU load".into(), value: format!("{c:.0}%") });
    }
    let (gt, ct) = (max("gpu_temp"), max("cpu_temp"));
    if let Some(t) = gt {
        metrics.push(Metric { label: "Hottest GPU reading".into(), value: format!("{t:.0} °C") });
    }
    if let Some(t) = ct {
        metrics.push(Metric { label: "Hottest CPU reading".into(), value: format!("{t:.0} °C") });
    }
    let mut notes = Vec::new();
    let mut note = |kind: &str, title: String, text: &str| notes.push(Note { kind: kind.into(), title, text: text.into() });
    if per_min >= 6.0 {
        note("measured", format!("{spikes} frames took more than {spike_limit:.0} ms"), "These are the hitches you feel as stutter. Frame times are measured directly.");
        note("hypothesis", "Likely causes of the spikes".into(), "On a first play-through, shader compilation is the most common cause and fades over time. Other causes are the game streaming data from a slow drive, memory running low, or background programs.");
    } else {
        note("measured", "Frame pacing is steady".into(), "Few frames stand out from the rest, so stutter in this recording is low.");
    }
    if let Some(g) = gpu {
        if g >= 90.0 {
            note("measured", format!("The GPU was busy {g:.0}% of the time"), "The graphics card was the limit in this recording.");
            note("hypothesis", "Lowering graphics settings is the most direct lever".into(), "Resolution, upscaling, shadows and anti-aliasing usually make the biggest difference when the GPU is the limit. This is a likely effect, not a promise.");
        } else if g < 70.0 && avg_fps < 55.0 {
            note("hypothesis", "Something other than the GPU may be holding the frame rate back".into(), "The GPU was not fully busy while the frame rate was low. Common reasons are a CPU limit on one or two busy cores, a frame cap or V-Sync, or loading stalls. MangoHud's total CPU load cannot show a single busy core.");
        }
    }
    if let Some(t) = gt.filter(|t| *t >= 87.0) {
        note("hypothesis", format!("The GPU reached {t:.0} °C"), "Many graphics cards slow themselves down around this temperature. Check airflow and fan curves if performance drops over time.");
    }
    if let Some(t) = ct.filter(|t| *t >= 95.0) {
        note("hypothesis", format!("The CPU reached {t:.0} °C"), "This is close to the point where most processors throttle. Check cooling if performance drops over time.");
    }
    if let Some((a, b)) = first_last("swap_used") {
        if b - a > 0.5 {
            note("measured", format!("Swap use grew by {:.1} GB during the recording", b - a), "The system was moving memory to disk, which often causes long hitches. Closing other programs may help.");
        }
    }
    let step = (ft.len() / 600).max(1);
    let frametimes = ft.chunks(step).map(|c| c.iter().copied().fold(0.0, f32::max)).collect();
    Ok(FrameReport { source: source.into(), system, frames: ft.len(), seconds: secs, metrics, frametimes, notes })
}

pub fn analyze_recording(path: &str) -> Result<FrameReport, String> {
    let p = Path::new(path);
    if !recording_dirs().iter().any(|d| p.parent() == Some(d.as_path())) {
        return Err("Only recordings from the MangoHud folders can be opened this way. Import other files instead.".into());
    }
    let text = fs::read_to_string(p).map_err(|e| format!("Could not read the recording: {e}"))?;
    analyze_mangohud(&p.file_name().unwrap_or_default().to_string_lossy(), &text)
}

#[cfg(test)]
mod tests {
    #[test]
    fn mangohud_csv() {
        let mut s = String::from("os,cpu,gpu,ram,kernel,driver,cpuscheduler\nArch,i3,GTX 1660,16GB,7.2,615,none\nfps,frametime,cpu_load,gpu_load,cpu_temp,gpu_temp,ram_used,swap_used,elapsed\n");
        for i in 0..600 {
            let ft = if i % 50 == 0 { 60.0 } else { 16.6 };
            s.push_str(&format!("60,{ft},40,95,60,70,8,0,{i}\n"));
        }
        let r = super::analyze_mangohud("t.csv", &s).unwrap();
        assert_eq!(r.frames, 600);
        assert!(r.notes.iter().any(|n| n.title.contains("GPU was busy")));
        assert!(r.metrics.iter().any(|m| m.label == "Frame-time spikes" && m.value.starts_with("12 ")));
    }
}
