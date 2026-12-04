pub mod cleanup;
pub mod cmd;
pub mod controllers;
pub mod diagnose;
pub mod engine;
pub mod gpu;
pub mod logs;
pub mod online;
pub mod others;
pub mod perf;
pub mod repair;
pub mod report;
pub mod steam;
pub mod store;
pub mod system;
pub mod vdf;
pub mod vulkan;
pub mod watch;

use serde::Serialize;
use std::{path::Path, thread, time::SystemTime};

#[derive(Serialize)]
pub struct Snapshot {
    pub scanned_at: u64,
    pub os: system::Os,
    pub cpu: system::Cpu,
    pub memory: system::Memory,
    pub disks: Vec<system::Disk>,
    pub mounts: Vec<system::Mount>,
    pub gpus: Vec<gpu::Gpu>,
    pub vulkan: vulkan::Vulkan,
    pub opengl: Option<gpu::OpenGl>,
    pub steam: steam::Steam,
    pub others: Vec<others::Other>,
    pub controllers: controllers::Controllers,
    pub findings: Vec<engine::Finding>,
}

pub fn collect(exe: &Path) -> Snapshot {
    let (vulkan, opengl, steam) = thread::scope(|s| {
        let v = s.spawn(|| vulkan::detect(exe));
        let g = s.spawn(gpu::opengl);
        let st = steam::detect();
        (v.join().unwrap(), g.join().unwrap(), st)
    });
    let mut snap = Snapshot {
        scanned_at: SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs()),
        os: system::os(),
        cpu: system::cpu(),
        memory: system::memory(),
        disks: system::disks(),
        mounts: system::mounts(),
        gpus: gpu::detect(&vulkan),
        vulkan,
        opengl,
        steam,
        others: others::detect(),
        controllers: controllers::detect(),
        findings: vec![],
    };
    snap.findings = engine::evaluate(&snap);
    snap
}
