// Demo backend for README screenshots. It stands in for the Tauri commands so
// the real interface in ui/ can be rendered in a plain browser.
//
// The machine, Steam library and games below are sample data. The log analysis
// (log-report.json) and the MangoHud analysis (frame-report.json) were produced
// by pd-core itself from a sample Proton log and a sample MangoHud recording.
(() => {
  const now = Math.floor(Date.now() / 1000);
  const H = 3600, D = 86400, GB = 1e9, GiB = 2 ** 30;
  const ROOT = "/home/sam/.local/share/Steam";
  const LIB2 = "/mnt/games/SteamLibrary";
  const LOG = window.PD_FIXTURES.log;
  const FRAME = window.PD_FIXTURES.frame;

  const tool = (name, dir, version) => ({ name, internal: null, path: `${ROOT}/steamapps/common/${dir}`, version, appid: null });
  const proton = [tool("Proton 10.0", "Proton 10.0", "10.0-2"), tool("Proton 9.0", "Proton 9.0 (Beta)", "9.0-4"), tool("Proton Experimental", "Proton - Experimental", "bleeding-edge")];
  const custom = [{ name: "GE-Proton10-4", internal: "GE-Proton10-4", path: "/home/sam/.steam/root/compatibilitytools.d/GE-Proton10-4", version: "GE-Proton10-4", appid: null }];

  const game = (appid, name, lib, opt) => ({
    appid, name, library: lib, install_dir: `${lib}/steamapps/common/${name}`, files_present: true, size: opt.size * GB,
    state: opt.state ?? "ready", build: String(14000000 + appid % 999999), last_updated: now - (opt.upd ?? 9) * D,
    last_played: opt.played != null ? now - opt.played : null, playtime_min: opt.min ?? null,
    compat: { forced: opt.forced ?? null, forced_internal: null, forced_installed: opt.forced ? true : null, prefix: opt.native ? null : `${lib}/steamapps/compatdata/${appid}/pfx`, prefix_version: opt.native ? null : "10.0-2", last_tool: opt.native ? null : "Proton 10.0" },
  });

  const EMBER = 2350010;
  const games = [
    game(EMBER, "Ember Hollow", ROOT, { size: 62, played: 25 * 60, min: 1890 }),
    game(2210430, "Starfall Tactics", ROOT, { size: 18, played: 3 * H, min: 7420, forced: "GE-Proton10-4" }),
    game(1874220, "Kestrel Run", LIB2, { size: 9.4, played: 2 * D, min: 640, native: true }),
    game(1660810, "Lanternwake", LIB2, { size: 34, played: 4 * D, min: 2210 }),
    game(2481970, "Brine & Bone", ROOT, { size: 5.2, played: 6 * D, min: 380 }),
    game(1402300, "Orbital Freight Co.", LIB2, { size: 12, played: 9 * D, min: 5120, native: true }),
    game(2015540, "Hollowmere Chronicles", LIB2, { size: 88, played: 15 * D, min: 9900 }),
    game(1789020, "Rustbelt Rally", ROOT, { size: 27, played: 21 * D, min: 860 }),
    game(2299410, "Paper Lantern Festival", ROOT, { size: 1.8, played: 40 * D, min: 95, native: true }),
    game(1931180, "Velvet Static", LIB2, { size: 44, state: "update-pending", played: 60 * D, min: 1220 }),
    game(2105030, "Gravewind", LIB2, { size: 71, upd: 1 }),
    game(1550460, "Tidecaller", ROOT, { size: 23, played: 90 * D, min: 410 }),
  ];

  const ev = (fact, source) => ({ fact, source });
  const sysFindings = [
    { rule: "vulkan.no-32bit", area: "graphics", severity: "warning", confidence: "likely", appid: null,
      title: "32-bit Vulkan driver for AMD is missing",
      explanation: "The 32-bit Vulkan loader is installed, but there is no 32-bit Vulkan driver for your graphics card. 32-bit Windows games under Proton will not find your GPU.",
      evidence: [ev("AMD Radeon RX 7800 XT uses kernel driver amdgpu", "/sys/bus/pci"), ev("No 32-bit library behind the amdgpu Vulkan driver manifest", "Vulkan driver manifests")],
      fixes: [{ title: "Install the packages with pacman", steps: ["32-bit packages come from the multilib repository. Make sure [multilib] is enabled in /etc/pacman.conf, then restart Steam."], commands: ["sudo pacman -S --needed lib32-vulkan-radeon lib32-vulkan-icd-loader"] }],
      repair: null },
    { rule: "steam.library-space", area: "storage", severity: "warning", confidence: "confirmed", appid: null,
      title: "Steam library is almost full",
      explanation: "Game updates, shader caches and Proton prefixes all need free space. When a drive fills up, updates fail and games can crash or refuse to start.",
      evidence: [ev(`8.6 GiB free of 931.5 GiB at ${LIB2}`, "Filesystem usage")],
      fixes: [{ title: "Free up space", steps: ["Uninstall games you are not playing, or move some to another library in Steam > Settings > Storage."], commands: [] }],
      repair: null },
  ];

  const snap = {
    scanned_at: now - 40,
    os: { name: "Arch Linux", id: "arch", version: null, family: "arch", ubuntu: false, kernel: "6.12.4-arch1-1", desktop: "KDE", session: "wayland", xwayland: true },
    cpu: { model: "AMD Ryzen 7 7800X3D 8-Core Processor", cores: 8, threads: 16, max_mhz: 5050, governor: "powersave" },
    memory: { total: 32 * GiB, available: 21.4 * GiB, swap_total: 8 * GiB, swap_free: 8 * GiB },
    disks: [{ name: "nvme0n1", model: "Samsung SSD 990 PRO 2TB", size: 2000 * GB, kind: "NVMe SSD" }, { name: "sda", model: "Crucial MX500 1TB", size: 1000 * GB, kind: "SSD" }],
    mounts: [{ device: "/dev/nvme0n1p2", path: "/", fs: "btrfs", total: 1990 * GB, free: 1120 * GB, readonly: false }, { device: "/dev/sda1", path: "/mnt/games", fs: "ext4", total: 1000 * GB, free: 9.2 * GB, readonly: false }],
    gpus: [{ slot: "0000:03:00.0", vendor_id: 0x1002, device_id: 0x747e, vendor: "AMD", name: "AMD Radeon RX 7800 XT", driver: "amdgpu", driver_version: "Mesa 24.3.1", userspace_version: "Mesa 24.3.1", primary: true, vram: 16 * GiB }],
    vulkan: {
      probe: { status: "ok", detail: null, instance_version: "1.4.303", devices: [{ name: "AMD Radeon RX 7800 XT (RADV NAVI32)", vendor_id: 0x1002, device_id: 0x747e, kind: "discrete GPU", api_version: "1.4.303", driver_name: "radv", driver_info: "Mesa 24.3.1-arch1.1", driver_version: "24.3.1", vram: 16 * GiB }] },
      loader64: "/usr/lib/libvulkan.so.1", loader32: "/usr/lib32/libvulkan.so.1",
      icds: [{ file: "/usr/share/vulkan/icd.d/radeon_icd.x86_64.json", library: "/usr/lib/libvulkan_radeon.so", bits: [64] }],
    },
    opengl: { vendor: "AMD", renderer: "AMD Radeon RX 7800 XT (radeonsi, navi32, LLVM 18.1.8, DRM 3.59, 6.12.4-arch1-1)", version: "4.6 (Core Profile) Mesa 24.3.1-arch1.1" },
    steam: { installs: [{
      kind: "native", root: ROOT, client_build: "1733265492", running: false, default_tool: "Proton 10.0",
      libraries: [
        { path: ROOT, exists: true, writable: true, total: 1990 * GB, free: 1120 * GB, games: 7, size: 202 * GB },
        { path: LIB2, exists: true, writable: true, total: 1000 * GB, free: 9.2 * GB, games: 5, size: 258 * GB },
      ],
      proton, runtimes: [{ name: "Steam Linux Runtime 3.0 (sniper)", internal: null, path: "", version: null, appid: 1628350 }, { name: "Steam Linux Runtime 1.0 (scout)", internal: null, path: "", version: null, appid: 1070560 }],
      custom_tools: custom, games,
    }] },
    others: [
      { source: "heroic", id: "a1b2", name: "Skyborne Keep", flatpak: true, runner: "GE-Proton10-4", runner_present: true, prefix: "/home/sam/Games/Heroic/Prefixes/Skyborne Keep", exe: null, install_dir: "/home/sam/Games/Heroic/SkyborneKeep", logs: [] },
      { source: "lutris", id: "c3d4", name: "Moth & Meridian", flatpak: false, runner: "wine-ge-8-26", runner_present: false, prefix: "/home/sam/Games/moth-meridian", exe: "/home/sam/Games/moth-meridian/drive_c/Moth/Moth.exe", install_dir: null, logs: [] },
    ],
    controllers: { devices: [{ name: "Sony DualSense Wireless Controller", vendor_id: 0x054c, product_id: 0x0ce6, bus: "USB", hidraw: ["/dev/hidraw3"], hidraw_ok: true, joystick: true }], uinput: true, rules: ["/usr/lib/udev/rules.d/70-steam-input.rules"], modules: ["hid_playstation"], xbox_adapter: false },
    findings: sysFindings,
  };

  const shortRun = { rule: "game.short-run", area: "game", severity: "warning", confidence: "likely", appid: EMBER,
    title: "The game closed 6 seconds after starting",
    explanation: "A run this short usually means the game crashed or gave up during startup. Unless you closed it yourself, the log of that launch below is the best clue.",
    evidence: [ev("Started Dec 04 21:41:08, closed after 6 s", "Steam console log"), ev("Started Dec 04 21:39:51, closed after 7 s", "Steam console log"), ev("Started Dec 04 21:38:02, closed after 5 s", "Steam console log")],
    fixes: [], repair: null };
  const order = { critical: 0, warning: 1, info: 2 };
  const diagFindings = [...LOG.findings, shortRun, sysFindings[0]].sort((a, b) => order[a.severity] - order[b.severity]);
  const diag = {
    id: "d-ember-1", appid: EMBER, game: "Ember Hollow", at: now - 4 * 60, verdict: "problems",
    summary: "The game's graphics device was lost and the game crashed during startup. Its log also shows video memory running out just before, and two Visual C++ libraries missing from the prefix.",
    next: ["Reset the Proton prefix so Proton reinstalls the Visual C++ runtime the game needs.", "If it still closes, install the missing 32-bit Vulkan driver and try again.", "Lower texture quality once the game starts, since video memory ran out."],
    findings: diagFindings,
    logs: [LOG, { ...LOG, source: "Steam log of the last launch", kind: "steam-session", lines: 214, findings: [], noise: [{ title: "Steam client chatter", count: 188 }], excerpt: [] }],
    sessions: [
      { start: "Dec 02 20:14:33", end: "Dec 02 22:51:10", seconds: 9397, lines: 120 },
      { start: "Dec 04 21:38:02", end: "Dec 04 21:38:07", seconds: 5, lines: 40 },
      { start: "Dec 04 21:39:51", end: "Dec 04 21:39:58", seconds: 7, lines: 41 },
      { start: "Dec 04 21:41:08", end: "Dec 04 21:41:14", seconds: 6, lines: 39 },
    ],
    logging: { launch_options: "PROTON_LOG=1 %command%", proton_log: true, mangohud: false, config_file: `${ROOT}/userdata/0/config/localconfig.vdf` },
    compat: "Proton 10.0", key: null,
  };
  const diags = [diag,
    { ...diag, id: "d-star", appid: 2210430, game: "Starfall Tactics", at: now - 2 * D, verdict: "possible", findings: diagFindings.slice(0, 2) },
    { ...diag, id: "d-lan", appid: 1660810, game: "Lanternwake", at: now - 5 * D, verdict: "unknown", findings: [] },
  ];

  const opts = [
    ["wined3d", "Use the older OpenGL renderer (WineD3D)", false], ["nvapi", "Turn on DLSS and NVIDIA features", false],
    ["nosync", "Turn off esync and fsync", false], ["wayland", "Use Proton's native Wayland mode", false],
    ["gamemode", "Stop running with GameMode", true], ["gamescope", "Run inside gamescope", false], ["overlay", "Turn off the Steam overlay", false],
  ].map(([id, label, on]) => ({ id, label, summary: "", on, missing: null }));

  const plan = (kind, appid) => {
    const g = games.find(x => x.appid === appid) ?? games[0];
    const src = `${g.library}/steamapps/compatdata/${appid}`;
    if (kind === "prefix-reset") return { kind, appid, game: g.name, title: "Reset the Proton prefix",
      summary: "Moves the game's Proton prefix aside. Steam builds a fresh one the next time the game starts. Nothing is deleted.",
      changes: [{ target: src, action: "move", before: src, after: `${src}.pd-backup-${now}` }],
      notes: ["Saves and settings that the game keeps inside the prefix stay in the moved folder. Steam Cloud saves download again by themselves.", "Undo moves the old prefix back. If a new prefix was created meanwhile, it is moved aside first.", "The first launch afterwards takes longer while Proton sets up the new prefix."],
      blocked: null };
    return { kind, appid, game: g.name, title: "Reset the shader cache", summary: "Moves the game's shader cache aside so Steam and the driver build it again. Nothing is deleted.",
      changes: [{ target: `${g.library}/steamapps/shadercache/${appid}`, action: "move", before: `${g.library}/steamapps/shadercache/${appid}`, after: `${g.library}/steamapps/shadercache/${appid}.pd-backup-${now}` }],
      notes: ["Expect some extra stutter the first time you play while shaders are rebuilt.", "Undo moves the old cache back."], blocked: null };
  };

  const repairs = [
    { id: "r1", at: now - 2 * D, plan: { ...plan("shader-reset", 2210430), title: "Reset the shader cache" }, verified: true, backup: `${ROOT}/steamapps/shadercache/2210430.pd-backup-${now - 2 * D}`, undo: {}, undone_at: null },
    { id: "r2", at: now - 6 * D, plan: { kind: "opt-on:gamemode", appid: EMBER, game: "Ember Hollow", title: "Run with GameMode", summary: "", changes: [], notes: [], blocked: null }, verified: true, backup: null, undo: {}, undone_at: null },
  ];

  let tick = 0;
  const wave = (base, amp, period, phase = 0) => base + amp * Math.sin((tick + phase) / period) + (Math.random() - 0.5) * amp * 0.4;
  const sample = () => {
    tick++;
    const cores = Array.from({ length: 16 }, (_, i) => Math.max(4, Math.min(100, i === 2 ? 97 : wave(48, 22, 3 + i % 4, i * 2))));
    return { at: now + tick, cpu: wave(52, 10, 4), cores, mhz: Math.round(wave(4700, 180, 5)), max_mhz: 5050, cpu_temp: wave(71, 3, 6), governor: "performance",
      mem_used: wave(13.2, 0.4, 8) * GiB, mem_total: 32 * GiB, swap_used: 0,
      pressure: { cpu: wave(1.2, 0.6, 3), memory: wave(0.2, 0.15, 4), io: wave(0.6, 0.4, 3) },
      gpus: [{ name: "AMD Radeon RX 7800 XT", util: Math.min(99, wave(96, 2.5, 3)), temp: wave(74, 2, 6), vram_used: wave(14.9, 0.2, 7) * GiB, vram_total: 16 * GiB, clock: Math.round(wave(2410, 40, 4)), clock_max: 2430, power: wave(241, 8, 3) }] };
  };

  const table = {
    scan: () => snap,
    diagnoses: () => diags,
    diagnose: () => diag,
    repairs: () => repairs,
    settings: () => ({ redact: true, report_logs: true, read_console: true, history_limit: 50, perf_interval_ms: 120, online: true, watch: true, notify: true }),
    support: () => ({ email: null }),
    launch_opts: () => opts,
    followups: () => [{ id: "r1", status: "fixed", text: "Looks fixed: before the change the game closed after 4 s, since then it ran for 1 h 52 min." }, { id: "r2", status: "ran", text: "Played twice since, for 2 h 10 min in total." }],
    protondb: () => ({ tier: "gold", trending: "platinum", reports: 412 }),
    repair_plan: ({ kind, appid }) => plan(kind, appid),
    log_list: () => [
      { path: LOG.source, kind: "proton", label: "Ember Hollow (Proton log)", appid: EMBER, bytes: 168000, modified: now - 4 * 60 },
      { path: "/home/sam/steam-2210430.log", kind: "proton", label: "Starfall Tactics (Proton log)", appid: 2210430, bytes: 2400000, modified: now - 2 * D },
      { path: `${ROOT}/logs/console_log.txt`, kind: "steam", label: "Steam console log", appid: null, bytes: 860000, modified: now - 3 * 60 },
    ],
    log_analyze: () => LOG,
    perf_sample: sample,
    mango_status: () => ({ installed: "/usr/bin/mangohud", folder: "/home/sam/.local/share/proton-doctor/mangohud", recordings: [{ path: "rec.csv", name: FRAME.source, bytes: 1100000, modified: now - 50 * 60 }] }),
    mango_analyze: () => FRAME,
    live: () => [],
    reports: () => [],
    rule_packs: () => [{ name: "Built-in rules", version: "1", description: "", file: null, patterns: 31, error: null }],
    data_dir: () => "/home/sam/.local/share/proton-doctor",
  };

  window.__TAURI__ = { core: { invoke: (cmd, args) => new Promise((ok, bad) => {
    const f = table[cmd];
    if (!f) return bad(`demo has no ${cmd}`);
    setTimeout(() => ok(f(args ?? {})), cmd === "scan" ? 50 : 0);
  }) } };
})();
