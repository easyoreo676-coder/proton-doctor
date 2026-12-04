use std::{
    io::Read,
    os::unix::process::ExitStatusExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub enum Program<'a> {
    VulkanProbe(&'a Path),
    GlxInfo,
    NvidiaSmi,
    ProtonDb(u32),
}

pub enum Link<'a> {
    ProtonDb(u32),
    Store(u32),
    Reddit,
    SteamForum,
    Mail { to: &'a str, subject: &'a str, body: &'a str },
}

fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

pub fn url(l: &Link) -> String {
    match l {
        Link::ProtonDb(id) => format!("https://www.protondb.com/app/{id}"),
        Link::Store(id) => format!("https://store.steampowered.com/app/{id}"),
        Link::Reddit => "https://www.reddit.com/r/linux_gaming/".into(),
        Link::SteamForum => "https://steamcommunity.com/app/221410/discussions/".into(),
        Link::Mail { to, subject, body } => format!("mailto:{}?subject={}&body={}", encode(to), encode(subject), encode(body)),
    }
}

fn clean(s: &str, n: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(n).collect()
}

fn detach(bin: PathBuf, args: Vec<String>) -> bool {
    match Command::new(bin).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        Ok(mut c) => {
            thread::spawn(move || c.wait());
            true
        }
        Err(_) => false,
    }
}

pub fn open(l: Link) -> Result<(), String> {
    let bin = which("xdg-open").ok_or("xdg-open is not installed, so links cannot be opened.")?;
    detach(bin, vec![url(&l)]).then_some(()).ok_or_else(|| "Could not open the link.".into())
}

pub fn notify(title: &str, body: &str) -> bool {
    which("notify-send").is_some_and(|b| detach(b, vec!["--app-name=Proton Doctor".into(), "--icon=io.github.protondoctor".into(), "--".into(), clean(title, 120), clean(body, 400)]))
}

pub enum Outcome {
    Done { code: Option<i32>, stdout: String },
    Signal(i32),
    Timeout,
    Missing,
}

pub fn which(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(name)).find(|p| p.is_file())
}

pub fn run(p: Program) -> Outcome {
    let pdb;
    let (bin, args, limit): (Option<PathBuf>, Vec<&str>, u64) = match p {
        Program::VulkanProbe(exe) => (Some(exe.to_path_buf()), vec!["--probe-vulkan"], 15),
        Program::GlxInfo => (which("glxinfo"), vec!["-B"], 8),
        Program::NvidiaSmi => (
            which("nvidia-smi"),
            vec!["--query-gpu=utilization.gpu,temperature.gpu,memory.used,memory.total,clocks.gr,clocks.max.gr,power.draw,name", "--format=csv,noheader,nounits"],
            4,
        ),
        Program::ProtonDb(id) => {
            pdb = format!("https://www.protondb.com/api/v1/reports/summaries/{id}.json");
            match which("curl") {
                Some(c) => (Some(c), vec!["-fsSL", "--proto", "=https", "--max-time", "10", "--max-filesize", "1000000", pdb.as_str()], 12),
                None => (which("wget"), vec!["-q", "-O", "-", "--https-only", "--timeout=10", pdb.as_str()], 12),
            }
        }
    };
    let Some(bin) = bin else { return Outcome::Missing };
    let Ok(mut child) = Command::new(bin)
        .args(args)
        .env_remove("VK_LOADER_DEBUG")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return Outcome::Missing;
    };
    let mut pipe = child.stdout.take();
    let reader = thread::spawn(move || {
        let mut s = String::new();
        if let Some(p) = pipe.as_mut() {
            let _ = p.take(1 << 20).read_to_string(&mut s);
        }
        s
    });
    let deadline = Instant::now() + Duration::from_secs(limit);
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(40)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Outcome::Timeout;
            }
        }
    };
    let stdout = reader.join().unwrap_or_default();
    match status.signal() {
        Some(sig) => Outcome::Signal(sig),
        None => Outcome::Done { code: status.code(), stdout },
    }
}
