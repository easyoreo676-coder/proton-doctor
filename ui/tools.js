const MAX_IMPORT = 64 << 20;
const basename = p => String(p).split("/").pop();
const famCmd = (map, fallback) => map[S.snap?.os.family] ?? fallback;

function readFile(file, then) {
  if (file.size > MAX_IMPORT) return toast("That file is larger than 64 MB. Copy the part around the problem into a smaller file and import that.", true);
  file.text().then(then);
}

function loading(title, text) {
  return `<div class="page"><h1>${esc(title)}</h1><p class="lede">${esc(text)}</p></div>`;
}

function failed(x) {
  return x && x.error ? `<div class="clear error">${esc(x.error)}</div>` : "";
}

function showPlan(p) {
  S.plan = p;
  const changes = p.changes.map(c => `<div class="change"><span class="mono">${esc(c.target)}</span>
    <div class="diff"><div class="was"><small>${c.action === "move" ? "Moves" : "Now"}</small>${esc(c.before)}</div><div class="becomes"><small>${c.action === "move" ? "To" : "After"}</small>${esc(c.after)}</div></div></div>`).join("");
  modal(`<h2>${esc(p.title)}</h2><p class="sub">${esc(p.game)}</p><p class="lede">${esc(p.summary)}</p>
    <h3 class="h3">Exact changes</h3>${changes}
    ${p.notes.length ? `<ul class="notes">${p.notes.map(n => `<li>${esc(n)}</li>`).join("")}</ul>` : ""}
    ${p.blocked ? `<p class="blocked">${esc(p.blocked)}</p>` : ""}
    <div class="m-actions"><button class="ghost" data-act="close">Cancel</button>${p.blocked ? `<button class="ghost" data-act="replan" data-focus>Check again</button>` : `<button class="primary" data-act="apply" data-focus>Apply change</button>`}</div>`);
}

function showDone(r) {
  modal(`<h2>${r.verified ? "Change applied and checked" : "Change applied, but the check failed"}</h2>
    <p class="lede">${r.verified ? "Proton Doctor read the file back and it contains exactly the change shown." : "The change was written, but reading it back did not match. Look at the file before starting Steam."}</p>
    <p class="lede">This does not prove the problem is gone. Play the game: the game's page and Repairs then show whether it ran longer than before.</p>
    ${r.backup ? `<p class="sub">Backup: <span class="mono">${esc(r.backup)}</span></p>` : ""}
    <div class="m-actions"><button class="ghost" data-act="undo" data-id="${esc(r.id)}">Undo</button><button class="primary" data-act="close" data-focus>Done</button></div>`);
}

function autoFixes() {
  const seen = new Set();
  const out = [];
  const add = (f, src) => {
    if (!f.repair) return;
    const k = f.repair.kind + f.repair.appid;
    if (seen.has(k)) return;
    seen.add(k);
    out.push({ f, src });
  };
  (S.snap?.findings ?? []).forEach(f => add(f, "System scan"));
  const latest = new Map();
  S.diags.forEach(d => { if (!latest.has(d.appid)) latest.set(d.appid, d); });
  latest.forEach(d => d.findings.forEach(f => add(f, `Diagnosis of ${d.game}, ${when(d.at)}`)));
  const done = new Set(S.repairs.filter(r => !r.undone_at).map(r => r.plan.kind + r.plan.appid));
  return out.filter(x => !done.has(x.f.repair.kind + x.f.repair.appid));
}

function logsView() {
  if (S.logReport) return logReportView(S.logReport);
  const list = need("logList", "log_list");
  return `<div class="page"><h1>Log analyzer</h1><p class="lede">Proton, Wine and Steam logs, sorted into real problems and harmless noise. Logs stay on this computer.</p>
    <div class="drop" id="drop"><div><b>Import a log file</b><p class="sub">Drop a file here, or choose one. Any Proton, Wine or Steam log works.</p></div><button class="ghost" data-act="pick" data-input="file-log">Choose file</button></div>
    <section class="sec"><div class="sec-head"><h2>Logs found on this computer</h2><button class="link" data-act="logs-refresh">Refresh</button></div>
      ${list === null ? `<p class="sub">Looking for logs…</p>` : failed(list) || (list.length ? `<div class="rows">${list.map(l => `<button class="row" data-act="log-open" data-path="${esc(l.path)}"><b>${esc(l.label)}</b><span class="tag">${l.kind === "proton" ? "Proton" : "Steam"}</span><span class="sub">${size(l.bytes)}${l.modified ? `, ${esc(ago(l.modified))}` : ""}</span><svg><use href="#i-chev"/></svg></button>`).join("")}</div>` : `<div class="clear">No logs found.</div>`)}
    </section>
    <section class="sec"><h2>Getting a Proton log</h2><p class="lede">Proton only writes a detailed log when asked. Open a game in My games and use <b>Turn on Proton logging</b>, or add this to the game's launch options in Steam yourself:</p>${cmd("PROTON_LOG=1 %command%")}<p class="sub">The log appears as ~/steam-APPID.log after the game has started once.</p></section>
  </div>`;
}

function logReportView(r) {
  const hidden = r.noise.reduce((n, x) => n + x.count, 0);
  const problems = r.findings.filter(f => f.confidence !== "investigate").length;
  const lines = r.excerpt.filter(l => S.logAll || l.tag !== "unknown");
  return `<div class="page"><button class="back" data-act="log-back"><svg><use href="#i-back"/></svg>${S.logFrom ? "Back to the game" : "Log analyzer"}</button>
    <h1>${esc(basename(r.source))}</h1><p class="lede mono-wrap">${esc(r.source)}</p>
    <div class="chips"><span><b>${r.lines.toLocaleString()}</b> lines</span><span><b>${problems}</b> ${problems === 1 ? "problem" : "problems"}</span><span><b>${r.unknown_errors}</b> unrecognised errors</span><span><b>${hidden.toLocaleString()}</b> harmless messages hidden</span>${r.modified ? `<span>Written ${esc(ago(r.modified))}</span>` : ""}</div>
    ${r.truncated ? `<p class="blocked">Only the first 256 MB of this log were read.</p>` : ""}
    <section class="sec">${r.findings.length ? `<div class="findings">${r.findings.map(finding).join("")}</div>` : `<div class="clear">Nothing in this log matches a known problem.</div>`}</section>
    ${r.noise.length ? `<section class="sec"><div class="sec-head"><h2>Hidden as harmless</h2><p>These appear in almost every log and are not a sign of trouble</p></div><dl class="facts">${r.noise.map(n => `<dt>${esc(n.title)}</dt><dd>${n.count.toLocaleString()}</dd>`).join("")}</dl></section>` : ""}
    ${r.excerpt.length ? `<section class="sec"><div class="sec-head"><h2>Relevant lines</h2><label class="toggle"><input type="checkbox" data-act="log-all" ${S.logAll ? "checked" : ""}>Include unrecognised errors</label></div>
      <div class="loglines">${lines.map(l => `<div class="ll ${esc(l.tag)}"><span>${l.n}</span><code>${esc(l.text)}</code></div>`).join("") || `<p class="sub">No lines to show.</p>`}</div></section>` : ""}
  </div>`;
}

let timer = null;
function startSampling() {
  if (timer) return;
  const tick = async () => {
    try {
      S.samples.push(await invoke("perf_sample"));
      if (S.samples.length > 90) S.samples.shift();
      const live = $("#live");
      if (live) live.innerHTML = liveHtml();
    } catch {}
  };
  tick();
  timer = setInterval(tick, S.settings?.perf_interval_ms ?? 1500);
}
function stopSampling() {
  clearInterval(timer);
  timer = null;
}

function spark(vals, max = 100) {
  const v = vals.filter(x => x != null);
  if (v.length < 2) return `<svg class="spark" viewBox="0 0 120 32"></svg>`;
  const top = Math.max(max, ...v);
  const pts = v.map((x, i) => `${((i / (v.length - 1)) * 120).toFixed(1)},${(30 - (x / top) * 28).toFixed(1)}`).join(" ");
  return `<svg class="spark" viewBox="0 0 120 32" preserveAspectRatio="none"><polyline points="${pts}"/></svg>`;
}

function meter(label, big, sub, series, max) {
  return `<div class="meter"><span class="sub">${label}</span><b>${big}</b><small>${sub}</small>${spark(series, max)}</div>`;
}

function liveHints(s, h) {
  const out = [];
  const recent = h.slice(-5);
  const avg = f => { const v = recent.map(f).filter(x => x != null); return v.length ? v.reduce((a, b) => a + b, 0) / v.length : null; };
  const cpu = avg(x => x.cpu);
  if (cpu != null && cpu >= 90) out.push(["measured", `CPU load averaged ${cpu.toFixed(0)}% over the last readings`, "The processor is fully busy. Games may be limited by it."]);
  const hot = s.cores.length ? Math.max(...s.cores) : 0;
  if (hot >= 95 && cpu != null && cpu < 60) out.push(["hypothesis", "One CPU core is maxed out while the rest are not", "Many games run their main loop on one thread. When that core is full, frame rate stops rising no matter how fast the GPU is."]);
  if (s.pressure.memory != null && s.pressure.memory >= 5) out.push(["measured", `Programs waited for memory ${s.pressure.memory.toFixed(1)}% of the last 10 seconds`, "That means memory is running short, which often shows up as long hitches. Closing other programs is the first thing to try."]);
  if (s.pressure.io != null && s.pressure.io >= 15) out.push(["measured", `Programs waited for the disk ${s.pressure.io.toFixed(1)}% of the last 10 seconds`, "Heavy disk waiting can cause loading hitches. Games on a hard drive are especially affected."]);
  if (s.cpu_temp != null && s.cpu_temp >= 90) out.push(["hypothesis", `The CPU is at ${s.cpu_temp.toFixed(0)} °C`, s.mhz && s.max_mhz && s.mhz < s.max_mhz * 0.85 ? "It is also running well below its top speed, which fits thermal throttling. Check cooling." : "Processors near this temperature often slow down to protect themselves."]);
  s.gpus.forEach(g => {
    if (g.util != null && g.util >= 95) out.push(["measured", `${g.name} is ${g.util.toFixed(0)}% busy`, "The graphics card is the limit right now. Lower graphics settings would help most."]);
    if (g.temp != null && g.temp >= 87) out.push(["hypothesis", `${g.name} is at ${g.temp.toFixed(0)} °C`, "Many cards lower their clocks around this temperature. Check airflow and fan curves."]);
    if (g.vram_used && g.vram_total && g.vram_used / g.vram_total > 0.92) out.push(["measured", `Video memory is ${((g.vram_used / g.vram_total) * 100).toFixed(0)}% full`, "When it runs out, textures move to slower system memory and the game stutters. Lower texture quality."]);
  });
  const sw = h.map(x => x.swap_used);
  if (sw.length > 4 && sw[sw.length - 1] - sw[0] > 256 << 20) out.push(["measured", "Swap use is growing", "The system is moving memory to disk right now, which causes hitches."]);
  return out;
}

function liveHtml() {
  const h = S.samples, s = h[h.length - 1];
  if (!s) return `<p class="sub">Taking the first readings…</p>`;
  const cards = [meter("CPU", s.cpu != null ? `${s.cpu.toFixed(0)}%` : "…", [s.mhz && `${s.mhz} of ${s.max_mhz ?? "?"} MHz`, s.cpu_temp != null && `${s.cpu_temp.toFixed(0)} °C`].filter(Boolean).join(", ") || "&nbsp;", h.map(x => x.cpu))];
  s.gpus.forEach((g, i) => cards.push(meter(esc(g.name), g.util != null ? `${g.util.toFixed(0)}%` : "n/a", [g.temp != null && `${g.temp.toFixed(0)} °C`, g.vram_used != null && `${mem(g.vram_used)} of ${mem(g.vram_total ?? 0)} VRAM`, g.clock && `${g.clock} MHz`, g.power != null && `${g.power.toFixed(0)} W`].filter(Boolean).join(", "), h.map(x => x.gpus[i]?.util))));
  cards.push(meter("Memory", `${mem(s.mem_used)}`, `of ${mem(s.mem_total)}${s.swap_used ? `, ${mem(s.swap_used)} in swap` : ""}`, h.map(x => (x.mem_used / x.mem_total) * 100)));
  const p = s.pressure;
  cards.push(meter("Waiting time", p.memory != null ? `${Math.max(p.cpu ?? 0, p.memory ?? 0, p.io ?? 0).toFixed(1)}%` : "n/a", p.memory != null ? `CPU ${p.cpu?.toFixed(1)}%, memory ${p.memory.toFixed(1)}%, disk ${p.io?.toFixed(1)}%` : "Pressure stall information is not available", h.map(x => Math.max(x.pressure.cpu ?? 0, x.pressure.memory ?? 0, x.pressure.io ?? 0)), 20));
  const cores = s.cores.length ? `<div class="cores" title="Load per CPU thread">${s.cores.map(c => `<i style="height:${Math.max(4, c).toFixed(0)}%"></i>`).join("")}</div>` : "";
  const hints = liveHints(s, h);
  return `<div class="meters">${cards.join("")}</div>${cores}
    <div class="sec-head" style="margin-top:22px"><h2>What the readings suggest</h2><p>Measured facts are kept apart from possible explanations</p></div>
    ${hints.length ? `<div class="notes-list">${hints.map(([k, t, x]) => `<div class="note ${k}"><span class="tag">${k === "measured" ? "Measured" : "Possible explanation"}</span><div><b>${esc(t)}</b><p>${esc(x)}</p></div></div>`).join("")}</div>` : `<p class="sub">Nothing unusual right now. Start the game, then watch these readings while the problem happens.</p>`}
    ${s.governor ? `<p class="sub" style="margin-top:12px">CPU frequency governor: ${esc(s.governor)}</p>` : ""}`;
}

function frameChart(ft) {
  if (!ft.length) return "";
  const sorted = ft.slice().sort((a, b) => a - b);
  const top = Math.max(sorted[Math.floor(sorted.length * 0.995)] * 1.3, 20);
  const med = sorted[Math.floor(sorted.length / 2)];
  const y = v => (150 - Math.min(v, top) / top * 140).toFixed(1);
  const pts = ft.map((v, i) => `${((i / Math.max(1, ft.length - 1)) * 1000).toFixed(1)},${y(v)}`).join(" ");
  return `<div class="chart"><svg viewBox="0 0 1000 160" preserveAspectRatio="none"><line x1="0" x2="1000" y1="${y(med)}" y2="${y(med)}" class="median"/><polyline points="${pts}"/></svg>
    <div class="chart-legend"><span>Frame time over the recording</span><span>Dashed line: median ${med.toFixed(1)} ms. Peaks are hitches.</span></div></div>`;
}

function frameView(r) {
  return `<section class="sec panel frame"><div class="sec-head"><h2>${esc(r.source)}</h2><button class="link" data-act="frame-close">Close</button></div>
    <p class="sub">${r.frames.toLocaleString()} frames over ${dur(Math.round(r.seconds))}</p>
    <div class="metrics">${r.metrics.map(m => `<div><span class="sub">${esc(m.label)}</span><b>${esc(m.value)}</b></div>`).join("")}</div>
    ${frameChart(r.frametimes)}
    <div class="notes-list">${r.notes.map(n => `<div class="note ${esc(n.kind)}"><span class="tag">${n.kind === "measured" ? "Measured" : "Possible explanation"}</span><div><b>${esc(n.title)}</b><p>${esc(n.text)}</p></div></div>`).join("")}</div>
    ${r.system.length ? `<dl class="facts" style="margin-top:14px">${r.system.map(m => `<dt>${esc(m.label)}</dt><dd>${esc(m.value)}</dd>`).join("")}</dl>` : ""}
  </section>`;
}

function perfView() {
  startSampling();
  const m = need("mango", "mango_status");
  const install = famCmd({ arch: "sudo pacman -S --needed mangohud lib32-mangohud", debian: "sudo apt install mangohud", fedora: "sudo dnf install mangohud", suse: "sudo zypper install mangohud" }, null);
  return `<div class="page"><h1>Performance</h1><p class="lede">Live readings from your system, and frame-time recordings from MangoHud. Measurements show what happened. Explanations are labelled as possibilities, because the same numbers can have different causes.</p>
    <section class="sec"><div id="live">${liveHtml()}</div></section>
    <section class="sec"><div class="sec-head"><h2>Frame times</h2><button class="ghost small" data-act="pick" data-input="file-csv">Import recording</button></div>
      ${m === null ? `<p class="sub">Checking for MangoHud…</p>` : failed(m) || `
        ${m.installed ? `<p class="lede">MangoHud is installed. To record a game, open it in My games and choose <b>Record performance with MangoHud</b>. Recordings land in <span class="mono">${esc(m.folder)}</span>.</p>`
          : `<p class="lede">FPS and frame times come from MangoHud, which is not installed.</p>${install ? cmd(install) : `<p class="sub">Install the mangohud package from your distribution.</p>`}`}
        ${m.recordings.length ? `<div class="rows sec">${m.recordings.map(r => `<button class="row" data-act="frame-open" data-path="${esc(r.path)}"><b>${esc(r.name)}</b><span class="sub">${size(r.bytes)}${r.modified ? `, ${esc(ago(r.modified))}` : ""}</span><svg><use href="#i-chev"/></svg></button>`).join("")}</div>` : `<p class="sub">No recordings yet.</p>`}`}
      ${S.frame ? frameView(S.frame) : ""}
    </section></div>`;
}

function repairsView() {
  const fixes = autoFixes();
  const manual = (S.snap?.findings ?? []).filter(f => f.fixes.some(x => x.commands.length));
  need("followups", "followups");
  return `<div class="page"><h1>Repairs</h1><p class="lede">Proton Doctor never changes anything on its own. Every repair shows its exact changes, waits for your approval, keeps a backup, and can be undone here.</p>
    <section class="sec"><div class="sec-head"><h2>Fixes Proton Doctor can apply</h2></div>
      ${fixes.length ? `<div class="rows">${fixes.map(({ f, src }) => `<div class="row static"><div><b>${esc(f.title)}</b><span class="sub">${esc(src)}</span></div><span class="tag ${f.severity}">${SEV[f.severity]}</span><button class="ghost small" data-act="plan" data-kind="${esc(f.repair.kind)}" data-app="${f.repair.appid}">Review fix</button></div>`).join("")}</div>`
        : `<div class="clear">Nothing to repair automatically right now. Diagnose a game to look for game-specific fixes.</div>`}
    </section>
    ${manual.length ? `<section class="sec"><div class="sec-head"><h2>Fixes you run yourself</h2><p>These need administrator rights, so Proton Doctor only shows the command</p></div>${manual.map(f => `<div class="manual"><b>${esc(f.title)}</b>${f.fixes.flatMap(x => x.commands).map(cmd).join("")}</div>`).join("")}</section>` : ""}
    <section class="sec"><div class="sec-head"><h2>Repair history</h2></div>
      ${S.repairs.length ? `<div class="rows">${S.repairs.map(r => `<div class="row static"><div><b>${esc(r.plan.title)}</b><span class="sub">${esc(r.plan.game)}, ${esc(when(r.at))}${r.backup ? `. Backup: ${esc(r.backup)}` : ""}</span>${r.undone_at ? "" : followFor(r.id)}</div>
        <span class="tag ${r.undone_at ? "" : r.verified ? "ok" : "warning"}">${r.undone_at ? `Undone ${esc(ago(r.undone_at))}` : r.verified ? "Applied and checked" : "Check failed"}</span>
        ${r.undone_at ? "" : `<button class="ghost small" data-act="undo" data-id="${esc(r.id)}">Undo</button>`}</div>`).join("")}</div>` : `<p class="sub">No repairs yet.</p>`}
    </section>
    ${cleanupHtml()}</div>`;
}

function reportsView() {
  const saved = need("saved", "reports");
  const d = S.draft;
  return `<div class="page"><h1>Reports</h1><p class="lede">A readable summary to share on GitHub, Reddit, ProtonDB or the Steam forums when asking for help. Personal details are removed before you see it, and nothing is shared unless you share it.</p>
    <section class="sec"><div class="toolbar"><select id="rep-src" class="select">
      <option value="">System only</option>${S.diags.map(x => `<option value="${esc(x.id)}" ${S.repSrc === x.id ? "selected" : ""}>${esc(x.game)}, diagnosed ${esc(when(x.at))}</option>`).join("")}
    </select><button class="primary${S.building ? " spin" : ""}" data-act="rep-build" ${S.building ? "disabled" : ""}>${S.building ? `<svg><use href="#i-refresh"/></svg>Creating…` : "Create report"}</button></div>
    ${d ? `<div class="redact ${d.redacted ? "" : "off"}">${d.redacted ? (d.redactions.length ? `Removed before sharing: ${d.redactions.map(r => `${esc(r.kind)} (${r.count})`).join(", ")}.` : "No personal details were found to remove.") : "Personal details were not removed, because redaction is off in Settings. Read the report carefully before sharing it."}</div>
      <pre class="preview">${esc(d.text)}</pre>
      <div class="actions"><button class="primary" data-act="rep-save">Save report</button><button class="ghost" data-act="rep-copy">Copy to clipboard</button></div>` : ""}
    </section>
    <section class="sec split">
      <div><div class="sec-head"><h2>Saved reports</h2></div>${saved === null ? `<p class="sub">Loading…</p>` : failed(saved) || (saved.length ? `<div class="rows">${saved.map(r => `<div class="row static"><div><b>${esc(r.title)}</b><span class="sub mono-wrap">${esc(r.path)}</span></div><span class="sub">${esc(ago(r.at))}</span></div>`).join("")}</div>` : `<p class="sub">None yet.</p>`)}</div>
      <div><div class="sec-head"><h2>Previous diagnoses</h2></div>${S.diags.length ? `<div class="rows">${S.diags.map(diagRow).join("")}</div>` : `<p class="sub">None yet.</p>`}</div>
    </section></div>`;
}

function settingsView() {
  const st = S.settings;
  const packs = need("packs", "rule_packs");
  const dir = need("dataDir", "data_dir");
  if (!st) return loading("Settings", "Loading…");
  const check = (k, label, help) => `<label class="setting"><input type="checkbox" data-set="${k}" ${st[k] ? "checked" : ""}><div><b>${label}</b><p class="sub">${help}</p></div></label>`;
  const pick = (k, label, opts) => `<label class="setting"><div><b>${label}</b></div><select class="select" data-set="${k}">${opts.map(([v, l]) => `<option value="${v}" ${st[k] === v ? "selected" : ""}>${l}</option>`).join("")}</select></label>`;
  return `<div class="page"><h1>Settings</h1>
    <section class="sec"><h2>Privacy</h2>
      ${check("redact", "Remove personal details from reports", "Your user name, home folder, computer name, Steam account IDs, IP and email addresses, and token-like strings.")}
      ${check("report_logs", "Include log lines in reports", "Adds the relevant lines from Proton and Steam logs. They are redacted like the rest of the report.")}
    </section>
    <section class="sec"><h2>Diagnostics</h2>
      ${check("read_console", "Read Steam's console log", "Used to find recent launches of a game and how long they ran.")}
      ${pick("history_limit", "Diagnoses to keep", [[10, "10"], [25, "25"], [50, "50"], [100, "100"], [200, "200"]])}
      ${pick("perf_interval_ms", "Live performance refresh", [[1000, "Every second"], [1500, "Every 1.5 seconds"], [3000, "Every 3 seconds"], [5000, "Every 5 seconds"]])}
    </section>
    <section class="sec"><div class="sec-head"><h2>Diagnostic rules</h2><button class="ghost small" data-act="pick" data-input="file-rules">Import rule pack</button></div>
      <p class="lede">Log rules are plain JSON, so anyone can add or improve them. An imported pack replaces built-in rules that share an id.</p>
      ${packs === null ? `<p class="sub">Loading…</p>` : failed(packs) || `<div class="rows">${packs.map(p => `<div class="row static"><div><b>${esc(p.name)}</b><span class="sub">${p.error ? esc(p.error) : `${plural(p.patterns, "pattern", "patterns")}${p.version ? `, version ${esc(p.version)}` : ""}${p.file ? "" : ", built in"}`}</span></div>${p.error ? `<span class="tag critical">Not loaded</span>` : ""}${p.file ? `<button class="ghost small" data-act="rule-remove" data-file="${esc(p.file)}">Remove</button>` : ""}</div>`).join("")}</div>`}
    </section>
    <section class="sec"><h2>While you play</h2>
      ${check("watch", "Watch games while they run", "Follows Steam's log and the game's Proton log while Proton Doctor is open, and points out known problems as they happen.")}
      ${check("notify", "Show desktop notifications", "When a game closes right after starting, or a serious problem shows up in its log.")}
    </section>
    <section class="sec"><h2>Online</h2>
      ${check("online", "Look up ratings on ProtonDB", "Sends only the game's App ID to protondb.com when you open a game. Nothing else leaves your computer.")}
      <p class="sub">Apart from this, Proton Doctor never connects to the internet. New rules arrive with new versions of the app, or when you import a rule pack.</p>
    </section>
    <section class="sec"><h2>Data</h2><p class="lede">History, backups, recordings and settings are stored in <span class="mono">${esc(typeof dir === "string" ? dir : "…")}</span>.</p>
      <div class="actions"><button class="ghost" data-act="clear-history" ${S.diags.length ? "" : "disabled"}>Clear diagnosis history</button></div></section>
    <section class="sec"><h2>About</h2><p class="sub">Proton Doctor 1.0.0. Free software under the GPL 3.0 or later.</p></section>
  </div>`;
}

Object.assign(VIEWS, { logs: logsView, perf: perfView, repairs: repairsView, reports: reportsView, settings: settingsView });

Object.assign(ACT, {
  pick: t => $("#" + t.dataset.input).click(),
  plan: async t => {
    t.disabled = true;
    try { showPlan(await call("repair_plan", { kind: t.dataset.kind, appid: Number(t.dataset.app) })); } catch {}
    t.disabled = false;
  },
  replan: async () => { try { showPlan(await call("repair_plan", { kind: S.plan.kind, appid: S.plan.appid })); } catch {} },
  apply: async t => {
    t.disabled = true;
    try {
      const r = await call("repair_apply", { plan: S.plan });
      S.repairs.unshift(r);
      S["opts_" + S.plan.appid] = undefined;
      S.followups = undefined;
      showDone(r);
      if (S.plan.kind === "mangohud-on") S.mango = undefined;
      render();
    } catch { t.disabled = false; }
  },
  undo: t => confirmBox("Undo this repair?", "Proton Doctor puts back exactly what was there before. Steam must be closed.", "Undo", async () => {
    const r = await call("repair_undo", { id: t.dataset.id });
    S.repairs = S.repairs.map(x => (x.id === r.id ? r : x));
    S["opts_" + r.plan.appid] = undefined;
    S.followups = undefined;
    toast("Repair undone");
    render();
  }),
  "logs-refresh": () => { S.logList = undefined; render(); },
  "log-open": async t => {
    t.disabled = true;
    try { S.logReport = await call("log_analyze", { path: t.dataset.path }); S.logFrom = null; render(true); } catch { t.disabled = false; }
  },
  "log-back": () => {
    S.logReport = null;
    if (S.logFrom) { S.view = "games"; S.game = S.logFrom; S.logFrom = null; }
    render(true);
  },
  "log-all": t => { S.logAll = t.checked; render(); },
  "diag-log": t => {
    const d = S.diags.find(x => x.id === t.dataset.id);
    if (!d) return;
    S.logReport = d.logs[Number(t.dataset.i)];
    S.logFrom = d.appid;
    S.view = "logs";
    render(true);
  },
  "frame-open": async t => { try { S.frame = await call("mango_analyze", { path: t.dataset.path }); render(); } catch {} },
  "frame-close": () => { S.frame = null; render(); },
  "report-from": t => { S.repSrc = t.dataset.id; S.view = "reports"; S.game = null; render(true); ACT["rep-build"](); },
  "rep-build": async () => {
    S.repSrc = $("#rep-src")?.value ?? S.repSrc ?? "";
    S.building = true;
    render();
    try { S.draft = await call("report_build", { diagnosis: S.repSrc || null }); } catch {}
    S.building = false;
    render();
  },
  "rep-save": async () => {
    try {
      const r = await call("report_save", { title: S.draft.title, text: S.draft.text });
      toast(`Saved to ${r.path}`);
      S.saved = undefined;
      render();
    } catch {}
  },
  "rep-copy": () => copy(S.draft.text, "Report copied"),
  "rule-remove": async t => { try { S.packs = await call("rule_remove", { file: t.dataset.file }); render(); toast("Rule pack removed"); } catch {} },
  "clear-history": () => confirmBox("Clear diagnosis history?", "All saved diagnoses are removed. Saved reports and repair history stay.", "Clear history", async () => {
    await call("history_clear");
    S.diags = [];
    S.shown = {};
    render();
  }),
});

FILES["file-log"] = f => readFile(f, async text => {
  try { S.logReport = await call("log_import", { name: f.name, text }); S.logFrom = null; S.view = "logs"; render(true); } catch {}
});
FILES["file-csv"] = f => readFile(f, async text => {
  try { S.frame = await call("mango_import", { name: f.name, text }); render(); } catch {}
});
FILES["file-rules"] = f => readFile(f, async text => {
  try { S.packs = await call("rule_import", { name: f.name, text }); render(); toast("Rule pack imported"); } catch {}
});

document.addEventListener("change", async e => {
  const k = e.target.dataset?.set;
  if (!k || !S.settings) return;
  const value = e.target.type === "checkbox" ? e.target.checked : Number(e.target.value);
  try {
    S.settings = await call("settings_save", { settings: { ...S.settings, [k]: value } });
    if (k === "perf_interval_ms") stopSampling();
    if (k === "online") Object.keys(S).filter(x => x.startsWith("pdb_")).forEach(x => delete S[x]);
    toast("Saved");
  } catch {}
});
document.addEventListener("dragover", e => { if (e.target.closest?.("#drop")) { e.preventDefault(); $("#drop").classList.add("over"); } });
document.addEventListener("dragleave", e => { if (e.target.closest?.("#drop")) $("#drop").classList.remove("over"); });
document.addEventListener("drop", e => {
  if (!e.target.closest?.("#drop")) return;
  e.preventDefault();
  const f = e.dataTransfer.files[0];
  if (f) FILES["file-log"](f);
});
