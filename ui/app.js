const { invoke } = window.__TAURI__.core;
const $ = s => document.querySelector(s);
const main = $("#main");
const S = { snap: null, view: "overview", game: null, query: "", filter: "all", open: new Set(), tech: false, busy: false, error: null, diags: [], shown: {}, diagnosing: null, repairs: [], settings: null, plan: null, samples: [], errors: [], live: [], liveSeq: 0, other: null, support: null };
const ACT = {};
const FILES = {};

const esc = v => String(v ?? "").replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
const plural = (n, one, many) => `${n} ${n === 1 ? one : many}`;
const size = b => b >= 1e12 ? `${(b / 1e12).toFixed(2)} TB` : b >= 1e9 ? `${(b / 1e9).toFixed(1)} GB` : b >= 1e6 ? `${Math.round(b / 1e6)} MB` : `${Math.max(1, Math.round(b / 1e3))} KB`;
const mem = b => b >= 2 ** 30 ? `${(b / 2 ** 30).toFixed(1)} GB` : `${Math.round(b / 2 ** 20)} MB`;
const ago = t => {
  if (!t) return null;
  const d = Date.now() / 1000 - t;
  if (d < 60) return "just now";
  if (d < 3600) return `${Math.floor(d / 60)} min ago`;
  if (d < 86400) return `${Math.floor(d / 3600)} h ago`;
  if (d < 86400 * 30) return plural(Math.floor(d / 86400), "day ago", "days ago");
  return new Date(t * 1000).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
};
const when = t => new Date(t * 1000).toLocaleString(undefined, { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
const dur = s => s < 60 ? `${s} s` : s < 3600 ? `${Math.floor(s / 60)} min ${s % 60} s` : `${Math.floor(s / 3600)} h ${Math.floor((s % 3600) / 60)} min`;
const rank = { critical: 0, warning: 1, info: 2 };
const worst = fs => fs.reduce((w, f) => (w === null || rank[f.severity] < rank[w] ? f.severity : w), null);
const SEV = { critical: "Blocks games", warning: "Needs attention", info: "Note" };
const CONF = { confirmed: "Confirmed", likely: "Highly likely", possible: "Possible", investigate: "Needs investigation" };
const STATE = { ready: ["", "Ready to play"], "update-pending": ["warning", "Update pending"], updating: ["warning", "Updating"], incomplete: ["critical", "Download incomplete"] };
const VK = { ok: "Working", "no-loader": "Not installed", error: "Fails to start", crashed: "Driver crashed", timeout: "Hangs on start", unavailable: "Could not be checked" };
const KIND = { native: "Native", flatpak: "Flatpak", snap: "Snap" };

const games = () => (S.snap?.steam.installs ?? []).flatMap(i => i.games.map(g => ({ ...g, install: i })));
const gameFindings = id => (S.snap?.findings ?? []).filter(f => f.appid === id);
const latestDiag = id => S.diags.find(d => d.id === S.shown[id]) ?? S.diags.find(d => d.appid === id && !d.key);

async function call(cmd, args) {
  try {
    return await invoke(cmd, args);
  } catch (e) {
    S.errors.push({ at: Date.now(), msg: `${cmd}: ${e}` });
    S.errors = S.errors.slice(-20);
    toast(String(e), true);
    throw e;
  }
}

function need(key, cmd, args) {
  if (S[key] === undefined) {
    S[key] = null;
    invoke(cmd, args).then(v => { S[key] = v; render(); }).catch(e => { S[key] = { error: String(e) }; render(); });
  }
  return S[key];
}

function proton(g) {
  const c = g.compat;
  if (c.forced) return { short: c.forced, note: "Chosen in this game's compatibility settings" };
  if (c.prefix) {
    const tool = c.last_tool && g.install.proton.find(t => t.path.endsWith("/" + c.last_tool));
    return { short: tool?.name ?? c.last_tool ?? "Proton", note: c.prefix_version ? `Last launched with it, prefix version ${c.prefix_version}` : "Has a Proton prefix" };
  }
  return { short: "Native or not launched", note: "No Proton prefix yet. This is a native Linux game, or it has not been launched." };
}

function cover(g, big) {
  const name = esc(g.name.length > 26 && !big ? g.name.slice(0, 24) + "…" : g.name);
  return `<div class="cover" style="--h:${(g.appid * 47) % 360}"><span>${name}</span><img src="cover://localhost/${g.appid}" alt="" loading="lazy"></div>`;
}

function tile(g) {
  const w = worst(gameFindings(g.appid)) ?? (STATE[g.state]?.[0] || null);
  return `<button class="tile" data-act="game" data-app="${g.appid}">
    <div style="position:relative">${cover(g)}${w && w !== "info" ? `<i class="flag ${w}"></i>` : ""}</div>
    <b title="${esc(g.name)}">${esc(g.name)}</b><small>${esc(proton(g).short)}</small></button>`;
}

const cmd = c => `<div class="cmd"><code>${esc(c)}</code><button data-act="copy" data-text="${esc(c)}" title="Copy command" aria-label="Copy command"><svg><use href="#i-copy"/></svg></button></div>`;

function finding(f) {
  const key = `${f.rule}:${f.appid ?? ""}:${f.title}`;
  const open = S.open.has(key);
  const evidence = f.evidence.map(e => `<li>${esc(e.fact)}<small>${esc(e.source)}</small></li>`).join("");
  const fixes = f.fixes.map(x => `<div class="fix"><b>${esc(x.title)}</b>${x.steps.map(s => `<p>${esc(s)}</p>`).join("")}${x.commands.map(cmd).join("")}</div>`).join("");
  const auto = f.repair ? `<div class="fix auto"><b>Proton Doctor can do this for you</b><p>You will see exactly what changes before anything is touched.</p><button class="ghost small" data-act="plan" data-kind="${esc(f.repair.kind)}" data-app="${f.repair.appid}">Review fix</button></div>` : "";
  return `<article class="finding ${f.severity}${open ? " open" : ""}">
    <button data-act="toggle" data-key="${esc(key)}" aria-expanded="${open}"><svg><use href="#i-chev"/></svg>
      <div class="f-main"><div class="f-title">${esc(f.title)}</div><p class="f-text">${esc(f.explanation)}</p></div>
      <div class="f-tags"><span class="tag ${f.severity}">${SEV[f.severity]}</span><span class="tag">${CONF[f.confidence]}</span></div>
    </button>
    <div class="f-body"><div><div class="f-inner">
      <div><h3>What Proton Doctor found</h3><ul class="evidence">${evidence}</ul></div>
      <div><h3>How to fix it</h3>${auto}${fixes || (auto ? "" : `<p class="sub">No fix is suggested yet. The evidence is what to share when asking for help.</p>`)}</div>
      ${f.fixes.some(x => x.commands.length) ? `<p class="f-note">Proton Doctor never runs these commands. Check that a command fits your system, then run it in a terminal.</p>` : ""}
    </div></div></div></article>`;
}

const AREAS = [["graphics", "Graphics"], ["steam", "Steam"], ["storage", "Storage"], ["game", "Games"]];
const BLIP = {
  ok: "l8,-5 l6,5 h8 l5,-30 l6,40 l5,-10 h8 l10,-8 l10,8",
  info: "l8,-5 l6,5 h8 l5,-30 l6,40 l5,-10 h8 l10,-8 l10,8",
  warning: "l6,-4 l6,4 h6 l5,-42 l6,56 l5,-14 h6 l8,-14 l10,14",
  critical: "l5,-46 l5,60 l5,-30 l5,24 l5,-40 l5,52 l5,-20 h6 l8,-10 l8,10",
};

function trace() {
  const y = 58;
  if (!S.snap) {
    return `<div class="trace"><svg class="line" viewBox="0 0 1000 90" preserveAspectRatio="none"><path class="grid" d="M0 ${y}H1000"/><path class="seg wait" d="M0 ${y}H1000"/></svg>
      <div class="areas">${AREAS.map(([, n]) => `<div><b>${n}</b><span>Checking</span></div>`).join("")}</div></div>`;
  }
  const segs = AREAS.map(([a, n], i) => {
    const fs = S.snap.findings.filter(f => f.area === a);
    const w = worst(fs) ?? "ok";
    const x0 = i * 250, c = x0 + 125;
    const label = w === "ok" ? "Looks fine" : w === "info" ? plural(fs.length, "note", "notes") : plural(fs.filter(f => f.severity !== "info").length, "problem", "problems");
    return { path: `<path class="seg ${w}" style="animation-delay:${i * 0.18}s" d="M${x0} ${y}H${c - 30}${BLIP[w]}H${x0 + 250}"/>`, label: `<div class="${w}"><b>${n}</b><span>${label}</span></div>` };
  });
  return `<div class="trace"><svg class="line" viewBox="0 0 1000 90" preserveAspectRatio="none"><path class="grid" d="M0 ${y}H1000"/>${segs.map(s => s.path).join("")}</svg>
    <div class="areas">${segs.map(s => s.label).join("")}</div></div>`;
}

function vkLine(v) {
  const p = v.probe;
  if (p.status !== "ok") return `<span class="dot critical"></span>${VK[p.status] ?? esc(p.status)}`;
  if (!p.devices.length) return `<span class="dot critical"></span>No devices`;
  return `Working, Vulkan ${esc(p.devices[0].api_version)}`;
}

const VERDICT = { problems: ["critical", "Problems found"], possible: ["warning", "Possible causes found"], unknown: ["info", "No cause found"] };

function diagRow(d) {
  const [tone, label] = VERDICT[d.verdict];
  return `<button class="row" ${d.key ? `data-act="show-other-diag" data-key="${esc(d.key)}"` : `data-act="show-diag" data-app="${d.appid}"`} data-id="${esc(d.id)}"><b>${esc(d.game)}</b><span class="tag ${tone}">${label}</span><span class="sub">${esc(ago(d.at))}</span><svg><use href="#i-chev"/></svg></button>`;
}

function overview() {
  if (S.error) return `<div class="page"><h1>The scan failed</h1><p class="lede error">${esc(S.error)}</p><div class="actions"><button class="ghost" data-act="rescan"><svg><use href="#i-refresh"/></svg>Try again</button></div></div>`;
  const s = S.snap;
  if (!s) return `<div class="page"><h1>Checking your system</h1><p class="lede">Reading hardware, drivers, Vulkan and Steam. Nothing is changed.</p>${trace()}</div>`;
  const fs = s.findings;
  const crit = fs.filter(f => f.severity === "critical").length, warn = fs.filter(f => f.severity === "warning").length, notes = fs.length - crit - warn;
  const head = crit ? plural(crit, "problem can", "problems can") + " stop games from running" : warn ? plural(warn, "thing needs", "things need") + " attention" : "No problems found";
  const all = games(), libs = s.steam.installs.reduce((n, i) => n + i.libraries.length, 0);
  const lede = `Checked ${plural(s.gpus.length, "graphics card", "graphics cards")}, Vulkan, ${plural(s.steam.installs.length, "Steam install", "Steam installs")}, ${plural(libs, "library", "libraries")} and ${plural(all.length, "game", "games")}.` +
    (crit && warn ? ` ${plural(warn, "other thing needs", "other things need")} attention too.` : crit + warn ? "" : notes ? ` ${plural(notes, "note is", "notes are")} below.` : " If a game misbehaves, open it in My games and run a diagnosis.");
  const g = s.gpus[0];
  const recent = all.filter(x => x.last_played).sort((a, b) => b.last_played - a.last_played).slice(0, 8);
  const shelf = recent.length ? recent : all.slice(0, 8);
  const steam = s.steam.installs[0];
  return `<div class="page">
    <h1>${head}</h1><p class="lede">${lede}</p>
    ${trace()}
    ${liveBanner(null)}
    ${fs.length ? `<section class="sec"><div class="sec-head"><h2>${crit + warn ? "Problems" : "Notes"}</h2><p>Open one to see the evidence and how to fix it</p></div><div class="findings">${fs.map(finding).join("")}</div></section>` : ""}
    ${S.diags.length ? `<section class="sec"><div class="sec-head"><h2>Recently diagnosed</h2><button class="link" data-act="view" data-view="reports">All diagnoses</button></div><div class="rows">${S.diags.slice(0, 4).map(diagRow).join("")}</div></section>` : ""}
    <section class="sec split">
      <div><div class="sec-head"><h2>This machine</h2><button class="link" data-act="view" data-view="system">System health</button></div>
        <dl class="facts">
          <dt>Graphics</dt><dd>${g ? esc(g.name) : "No graphics card found"}</dd>
          <dt>Driver</dt><dd>${g ? esc([g.driver, g.driver_version].filter(Boolean).join(" ")) || "None" : "None"}</dd>
          <dt>Vulkan</dt><dd>${vkLine(s.vulkan)}</dd>
          <dt>System</dt><dd>${esc(s.os.name)}${s.os.version ? ` <small>${esc(s.os.version)}</small>` : ""}</dd>
          <dt>Kernel</dt><dd>${esc(s.os.kernel)}</dd>
          <dt>Session</dt><dd>${esc([s.os.desktop, s.os.session === "wayland" ? "Wayland" : s.os.session === "x11" ? "X11" : s.os.session].filter(Boolean).join(" on ")) || "Unknown"}</dd>
        </dl></div>
      <div><div class="sec-head"><h2>Steam</h2><button class="link" data-act="view" data-view="games">My games</button></div>
        ${steam ? `<dl class="facts">
          <dt>Install</dt><dd>${KIND[steam.kind] ?? esc(steam.kind)}${steam.running ? " <small>running</small>" : ""}</dd>
          <dt>Games</dt><dd>${all.length}</dd>
          <dt>Proton</dt><dd>${esc(steam.proton.concat(steam.custom_tools).map(t => t.name).join(", ")) || "None installed yet"}</dd>
          <dt>Libraries</dt><dd>${steam.libraries.map(l => `${esc(size(l.free))} free <small>${esc(l.path)}</small>`).join("<br>")}</dd>
        </dl>` : `<div class="clear"><b>Steam was not found.</b> Start Steam once so it creates its folders, then rescan.</div>`}
      </div>
    </section>
    ${shelf.length ? `<section class="sec"><div class="sec-head"><h2>${recent.length ? "Recently played" : "Your games"}</h2><button class="link" data-act="view" data-view="games">All games</button></div><div class="shelf">${shelf.map(tile).join("")}</div></section>` : ""}
  </div>`;
}

function filteredOthers() {
  const q = S.query.trim().toLowerCase();
  if (!["all", "others", "attention"].includes(S.filter)) return [];
  return others().filter(o => (!q || o.name.toLowerCase().includes(q)) && (S.filter !== "attention" || o.runner_present === false));
}

function filtered() {
  const q = S.query.trim().toLowerCase();
  if (S.filter === "others") return [];
  return games().filter(g => {
    if (q && !g.name.toLowerCase().includes(q) && !String(g.appid).includes(q)) return false;
    const c = g.compat;
    if (S.filter === "proton") return !!(c.forced || c.prefix);
    if (S.filter === "native") return !(c.forced || c.prefix);
    if (S.filter === "attention") return gameFindings(g.appid).some(f => f.severity !== "info") || g.state !== "ready";
    return true;
  });
}

function gridHtml() {
  const list = filtered(), extra = filteredOthers();
  if (!S.snap.steam.installs.length && !others().length) return `<div class="clear"><b>Steam was not found.</b> Proton Doctor looks for native, Flatpak and Snap Steam in your home folder. Start Steam once, then rescan.</div>`;
  if (!list.length && !extra.length) return `<div class="clear">${S.query ? `No games match “${esc(S.query)}”.` : S.filter === "others" ? "No games from Lutris, Heroic or Bottles were found." : "No games in this view."}</div>`;
  return `<div class="grid-games">${list.map(tile).join("")}${extra.map(otherTile).join("")}</div>`;
}

function gamesView() {
  if (!S.snap) return overview();
  if (S.other) return otherView(others().find(o => otherKey(o) === S.other));
  if (S.game !== null) return gameView(games().find(g => g.appid === S.game));
  const all = games(), ext = others();
  const n = f => { const o = S.filter; S.filter = f; const c = filtered().length + filteredOthers().length; S.filter = o; return c; };
  const segs = [["all", "All"], ["proton", "Proton"], ["native", "Native"], ...(ext.length ? [["others", "Other launchers"]] : []), ["attention", "Needs attention"]];
  return `<div class="page"><h1>My games</h1><p class="lede">${plural(all.length, "game", "games")} installed through Steam${ext.length ? `, and ${ext.length} from Lutris, Heroic or Bottles` : ""}. Open one to see how it is set up and to diagnose it.</p>
    <div class="toolbar">
      <label class="search"><svg><use href="#i-search"/></svg><input id="q" placeholder="Search by name or App ID" value="${esc(S.query)}" autocomplete="off"></label>
      <div class="seg-ctl" id="filters">${segs.map(([k, l]) => `<button data-act="filter" data-filter="${k}" class="${S.filter === k ? "on" : ""}">${l}<small>${n(k)}</small></button>`).join("")}</div>
    </div>
    <div id="grid">${gridHtml()}</div></div>`;
}

function launches(d) {
  if (!d.sessions.length) return `<div><h3 class="h3">Recent launches</h3><p class="sub">Steam's log has no launches of this game.</p></div>`;
  return `<div><h3 class="h3">Recent launches</h3><dl class="facts">${d.sessions.slice().reverse().slice(0, 6).map(s => {
    const short = s.seconds != null && s.seconds < 20;
    return `<dt>${esc(s.start)}</dt><dd>${short ? `<span class="dot warning"></span>` : ""}${s.seconds == null ? "Still running, or the log was cut off" : `Ran ${dur(s.seconds)}`}</dd>`;
  }).join("")}</dl></div>`;
}

function logsRead(d) {
  if (!d.logs.length) return `<div><h3 class="h3">Logs read</h3><p class="sub">No logs for this game were found.</p></div>`;
  return `<div><h3 class="h3">Logs read</h3><div class="rows">${d.logs.map((l, i) => {
    const hidden = l.noise.reduce((n, x) => n + x.count, 0);
    return `<button class="row" data-act="diag-log" data-id="${esc(d.id)}" data-i="${i}"><b>${l.kind === "proton" ? "Proton log" : l.kind === "steam-session" ? "Steam log of the last launch" : esc(basename(l.source))}</b><span class="sub">${plural(l.lines, "line", "lines")}, ${hidden} harmless hidden</span><svg><use href="#i-chev"/></svg></button>`;
  }).join("")}</div></div>`;
}

function diagView(d) {
  const [tone, label] = VERDICT[d.verdict];
  return `<section class="sec"><div class="verdict ${tone}">
      <div><h2>${label}</h2><p>${esc(d.summary)}</p>${d.next.length ? `<ul>${d.next.map(n => `<li>${esc(n)}</li>`).join("")}</ul>` : ""}</div>
      <div class="v-meta"><span class="sub">${esc(when(d.at))}</span><button class="link" data-act="report-from" data-id="${esc(d.id)}">Create report</button></div>
    </div>
    ${d.findings.length ? `<div class="findings">${d.findings.map(finding).join("")}</div>` : ""}
    <div class="split sec">${d.key ? "" : launches(d)}${logsRead(d)}</div></section>`;
}

function gameView(g) {
  if (!g) { S.game = null; return gamesView(); }
  const d = latestDiag(g.appid);
  const hist = S.diags.filter(x => x.appid === g.appid && !x.key);
  const p = proton(g);
  const [sc, st] = STATE[g.state] ?? ["", g.state];
  const meta = [g.playtime_min ? `${(g.playtime_min / 60).toFixed(g.playtime_min < 600 ? 1 : 0)} h played` : null, g.last_played ? `last played ${ago(g.last_played)}` : null].filter(Boolean).join(", ");
  const busy = S.diagnosing === g.appid;
  const lg = d?.logging;
  const tools = [
    lg?.proton_log ? ["proton-log-off", "Turn off Proton logging"] : ["proton-log-on", "Turn on Proton logging"],
    lg?.mangohud ? ["mangohud-off", "Stop recording with MangoHud"] : ["mangohud-on", "Record performance with MangoHud"],
    ["shader-reset", "Reset shader cache"],
    g.compat.prefix && ["prefix-reset", "Reset Proton prefix"],
    g.compat.forced && ["compat-clear", `Stop forcing ${g.compat.forced}`],
  ].filter(Boolean);
  const pre = gameFindings(g.appid);
  return `<div class="page"><button class="back" data-act="back"><svg><use href="#i-back"/></svg>My games</button>
    <div class="detail">
      <div>${cover(g, true)}
        <div class="tools"><h3 class="h3">Launch options</h3>${launchTools(g)}
        <h3 class="h3">Game tools</h3>${tools.map(([k, l]) => `<button class="tool" data-act="plan" data-kind="${k}" data-app="${g.appid}">${esc(l)}</button>`).join("")}
        <p class="sub">Each change shows exactly what it does first and can be undone in Repairs.</p></div>
      </div>
      <div>
        <h1>${esc(g.name)}</h1>
        <div class="state"><span class="dot ${sc}"></span>${st}${meta ? `<span class="sub" style="margin-left:12px">${esc(meta)}</span>` : ""}</div>
        <div class="actions"><button class="primary${busy ? " spin" : ""}" data-act="diagnose" data-app="${g.appid}" ${busy ? "disabled" : ""}>${busy ? `<svg><use href="#i-refresh"/></svg>Diagnosing…` : d ? "Diagnose again" : "Diagnose game"}</button>
          <p>${busy ? "Reading logs and checking the system. This takes a few seconds." : "Reads this game's Proton and Steam logs, checks its prefix and files, and adds the system checks. Nothing is changed."}</p></div>
        ${liveBanner(g.appid)}
        ${d ? diagView(d) : pre.length ? `<section class="sec findings">${pre.map(finding).join("")}</section>` : ""}
        ${gameRepairs(g)}
        <section class="sec">${protondbBox(g)}</section>
        <section class="sec"><dl class="facts">
          <dt>Compatibility</dt><dd>${esc(p.short)}<br><span class="sub">${esc(p.note)}</span></dd>
          ${lg ? `<dt>Launch options</dt><dd>${lg.launch_options ? `<span class="mono">${esc(lg.launch_options)}</span>` : "None"}</dd>` : ""}
          <dt>Steam App ID</dt><dd>${g.appid}</dd>
          <dt>Install folder</dt><dd>${g.files_present ? "" : `<span class="dot critical"></span>`}<span class="mono">${esc(g.install_dir)}</span><br><span class="sub">${size(g.size)}</span></dd>
          ${g.compat.prefix ? `<dt>Proton prefix</dt><dd><span class="mono">${esc(g.compat.prefix)}</span></dd>` : ""}
          <dt>Steam</dt><dd>${KIND[g.install.kind] ?? esc(g.install.kind)} install</dd>
          ${g.last_updated ? `<dt>Last updated</dt><dd>${esc(ago(g.last_updated))}</dd>` : ""}
          ${g.build ? `<dt>Build</dt><dd>${esc(g.build)}</dd>` : ""}
        </dl></section>
        <section class="sec"><div class="sec-head"><h2>Diagnosis history</h2></div>
          ${hist.length ? `<div class="rows">${hist.map(x => `<button class="row${d && x.id === d.id ? " on" : ""}" data-act="show-diag" data-id="${esc(x.id)}" data-app="${x.appid}"><b>${esc(when(x.at))}</b><span class="tag ${VERDICT[x.verdict][0]}">${VERDICT[x.verdict][1]}</span><span class="sub">${plural(x.findings.length, "finding", "findings")}</span></button>`).join("")}</div>` : `<p class="sub">No diagnoses yet.</p>`}
        </section>
      </div>
    </div></div>`;
}

const facts = rows => `<dl class="facts">${rows.filter(Boolean).map(([k, v, tech]) => `<dt${tech ? ' class="tech"' : ""}>${k}</dt><dd${tech ? ' class="tech"' : ""}>${v}</dd>`).join("")}</dl>`;
const bar = (used, total) => {
  const pct = total ? Math.min(100, (used / total) * 100) : 0;
  return `<div class="bar"><i class="${pct > 95 ? "critical" : pct > 88 ? "warning" : ""}" style="width:${pct.toFixed(1)}%"></i></div>`;
};
const ruleHit = (...ids) => worst((S.snap?.findings ?? []).filter(f => ids.includes(f.rule)));

function systemView() {
  const s = S.snap;
  if (!s) return overview();
  const m = s.memory, v = s.vulkan;
  const hw = facts([
    ["Processor", `${esc(s.cpu.model)}<br><span class="sub">${s.cpu.cores} cores, ${s.cpu.threads} threads${s.cpu.max_mhz ? `, up to ${(s.cpu.max_mhz / 1000).toFixed(2)} GHz` : ""}</span>`],
    s.cpu.governor && ["CPU governor", esc(s.cpu.governor), true],
    ["Memory", `${mem(m.total)} <small>${mem(m.available)} available</small>${bar(m.total - m.available, m.total)}`],
    ["Swap", m.swap_total ? `${mem(m.swap_total)} <small>${mem(m.swap_free)} free</small>` : "None"],
    ["Storage", s.disks.map(d => `${esc(d.model ?? d.name)} <small>${esc(d.kind)}, ${size(d.size)}</small>`).join("<br>") || "None found"],
  ]);
  const os = facts([
    ["Distribution", `${esc(s.os.name)}${s.os.version ? ` <small>${esc(s.os.version)}</small>` : ""}`],
    ["Kernel", esc(s.os.kernel)],
    ["Desktop", esc(s.os.desktop ?? "Unknown")],
    ["Display server", s.os.session === "wayland" ? `Wayland${s.os.xwayland ? " <small>with XWayland</small>" : ""}` : s.os.session === "x11" ? "X11" : esc(s.os.session ?? "Unknown")],
    ["Package family", esc(s.os.family), true],
  ]);
  const gpu = s.gpus.map(g => {
    const hit = g.driver === "nvidia" ? ruleHit("nvidia.version-mismatch") : null;
    return facts([
      ["Card", `${esc(g.name)}${g.primary && s.gpus.length > 1 ? " <small>primary</small>" : ""}`],
      ["Vendor", esc(g.vendor)],
      ["Kernel driver", g.driver ? esc(g.driver) : `<span class="dot critical"></span>No driver bound`],
      ["Driver version", `${hit ? `<span class="dot ${hit}"></span>` : ""}${esc(g.driver_version ?? "Unknown")}${g.userspace_version && g.userspace_version !== g.driver_version ? ` <small>libraries ${esc(g.userspace_version)}</small>` : ""}`],
      g.vram && ["Video memory", mem(g.vram)],
      ["PCI", `<span class="mono">${esc(g.slot)} ${g.vendor_id.toString(16).padStart(4, "0")}:${g.device_id.toString(16).padStart(4, "0")}</span>`, true],
    ]);
  }).join("") || `<p class="sub">No display controllers found under /sys/bus/pci.</p>`;
  const glPkg = { arch: "mesa-utils", debian: "mesa-utils", fedora: "glx-utils", suse: "Mesa-demo-x" }[s.os.family];
  const gl = s.opengl ? facts([["OpenGL", esc(s.opengl.version ?? "Unknown")], ["Renderer", esc(s.opengl.renderer ?? "Unknown")]]) : `<p class="sub tech" style="margin:10px 0">OpenGL details need glxinfo${glPkg ? ` (package ${glPkg})` : ""}, which is not installed. Nothing else depends on it.</p>`;
  const vkHit = ruleHit("vulkan.not-installed", "vulkan.init-failed", "vulkan.no-devices", "vulkan.software-only");
  const b32 = ruleHit("vulkan.no-32bit");
  const vk = facts([
    ["Status", `${vkHit ? `<span class="dot ${vkHit}"></span>` : ""}${VK[v.probe.status] ?? esc(v.probe.status)}${v.probe.detail ? `<br><span class="sub">${esc(v.probe.detail)}</span>` : ""}`],
    v.probe.instance_version && ["Loader version", esc(v.probe.instance_version)],
    ...v.probe.devices.map(d => ["Device", `${esc(d.name)} <small>Vulkan ${esc(d.api_version)}</small><br><span class="sub">${esc([d.driver_name, d.driver_info].filter(Boolean).join(", ") || d.driver_version)}${d.vram ? `, ${mem(d.vram)}` : ""}, ${esc(d.kind)}</span>`]),
    ["64-bit loader", v.loader64 ? `Installed <small class="mono">${esc(v.loader64)}</small>` : `<span class="dot critical"></span>Missing`],
    ["32-bit loader", v.loader32 ? `Installed <small class="mono">${esc(v.loader32)}</small>` : `<span class="dot ${b32 ?? "muted"}"></span>Missing`],
    b32 && v.loader32 && ["32-bit driver", `<span class="dot ${b32}"></span>Missing for your graphics card`],
  ]);
  const icd = `<table class="icd tech"><tbody>${v.icds.map(i => `<tr><td class="mono">${esc(i.file)}</td><td>${i.bits.length ? i.bits.join(" + ") + "-bit" : "library not found"}</td></tr>`).join("")}</tbody></table>`;
  const steam = s.steam.installs.map(i => {
    const tools = i.proton.concat(i.custom_tools);
    return `<section class="panel wide"><h2>Steam <span class="sub">${esc((KIND[i.kind] ?? i.kind).toLowerCase())} install</span></h2>${facts([
      ["Location", `<span class="mono">${esc(i.root)}</span>`],
      ["Status", i.running ? "Running" : "Not running"],
      i.client_build && ["Client build", esc(i.client_build), true],
      ["Default tool", esc(i.default_tool ?? "Steam's default")],
      ["Proton", tools.map(t => `${esc(t.name)}${t.version ? ` <small>${esc(t.version)}</small>` : ""}`).join("<br>") || "None installed. Steam downloads Proton the first time a Windows game needs it."],
      ["Runtimes", i.runtimes.map(t => esc(t.name)).join("<br>") || "None installed"],
      ...i.libraries.map(l => ["Library", `${!l.exists || !l.writable ? `<span class="dot ${l.exists ? "critical" : "warning"}"></span>` : ""}<span class="mono">${esc(l.path)}</span><br><span class="sub">${plural(l.games, "game", "games")}, ${size(l.size)}${l.total ? `, ${size(l.free)} free of ${size(l.total)}` : ""}${!l.exists ? ", folder missing" : !l.writable ? ", not writable" : ""}</span>${l.total ? bar(l.total - l.free, l.total) : ""}`]),
    ])}</section>`;
  }).join("") || `<section class="panel wide"><h2>Steam</h2><p class="sub">Steam was not found in any of the usual places.</p></section>`;
  const mounts = facts(s.mounts.map(x => [`<span class="mono">${esc(x.path)}</span>`, `${size(x.total - x.free)} used of ${size(x.total)} <small>${esc(x.fs)}${x.readonly ? ", read-only" : ""}</small>${bar(x.total - x.free, x.total)}`]));
  return `<div class="page ${S.tech ? "show-tech" : ""}">
    <div class="sec-head" style="align-items:flex-end"><div><h1>System health</h1><p class="lede">What Proton Doctor read from your system. Only real problems are marked.</p></div>
    <label class="toggle"><input type="checkbox" id="tech" ${S.tech ? "checked" : ""}>Technical details</label></div>
    <div class="cols sec">
      <section class="panel"><h2>Hardware</h2>${hw}</section>
      <section class="panel"><h2>Operating system</h2>${os}</section>
      <section class="panel"><h2>Graphics</h2>${gpu}${gl}</section>
      <section class="panel"><h2>Vulkan</h2>${vk}${icd}</section>
      ${steam}
      ${controllersPanel(s)}
      <section class="panel wide"><h2>Filesystems</h2>${mounts}</section>
    </div></div>`;
}

const VIEWS = { overview, games: gamesView, system: systemView };

function render(reset) {
  const v = S.view;
  if (v !== "perf" && typeof stopSampling === "function") stopSampling();
  main.innerHTML = (VIEWS[v] ?? overview)();
  document.querySelectorAll("#nav [data-view]").forEach(b => b.classList.toggle("on", b.dataset.view === v));
  const s = S.snap;
  $("#c-games").textContent = s ? games().length + (s.others?.length ?? 0) : "";
  const sys = s ? s.findings.filter(f => f.appid == null && f.severity !== "info") : [];
  const sc = $("#c-system");
  sc.textContent = sys.length || "";
  sc.className = "count " + (worst(sys) === "critical" ? "bad" : sys.length ? "warn" : "");
  const fixable = typeof autoFixes === "function" ? autoFixes().length : 0;
  $("#c-repairs").textContent = fixable || "";
  $("#c-repairs").className = "count " + (fixable ? "warn" : "");
  if (reset) main.scrollTop = 0;
}

function stamp() {
  $("#scanned").textContent = S.busy ? "Scanning…" : S.snap ? `Scanned ${ago(S.snap.scanned_at)}` : "";
}

async function scan() {
  if (S.busy) return;
  S.busy = true;
  S.error = null;
  const btn = $("#rescan");
  btn.disabled = true;
  btn.classList.add("spin");
  stamp();
  if (!S.snap) render();
  try {
    S.snap = await invoke("scan");
  } catch (e) {
    S.error = String(e);
  }
  S.busy = false;
  btn.disabled = false;
  btn.classList.remove("spin");
  stamp();
  render();
}

function toast(msg, bad) {
  const t = $("#toast");
  t.textContent = msg;
  t.classList.toggle("bad", !!bad);
  t.classList.add("on");
  clearTimeout(toast.t);
  toast.t = setTimeout(() => t.classList.remove("on"), bad ? 6000 : 1800);
}

async function copy(text, msg) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const a = document.createElement("textarea");
    a.value = text;
    document.body.append(a);
    a.select();
    document.execCommand("copy");
    a.remove();
  }
  toast(msg ?? "Copied");
}

function modal(html) {
  const m = $("#modal");
  m.querySelector(".dialog").innerHTML = html;
  m.hidden = false;
  (m.querySelector("[data-focus]") ?? m.querySelector("button"))?.focus();
}

function closeModal() {
  $("#modal").hidden = true;
}

function confirmBox(title, text, label, run) {
  ACT.confirmed = async t => { t.disabled = true; try { await run(); closeModal(); } catch { t.disabled = false; } };
  modal(`<h2>${esc(title)}</h2><p class="lede">${esc(text)}</p><div class="m-actions"><button class="ghost" data-act="close">Cancel</button><button class="primary" data-act="confirmed" data-focus>${esc(label)}</button></div>`);
}

Object.assign(ACT, {
  view: t => { S.view = t.dataset.view; S.game = null; S.other = null; render(true); },
  game: t => { S.view = "games"; S.other = null; S.game = Number(t.dataset.app); render(true); },
  back: () => { S.game = null; S.other = null; render(true); },
  filter: t => {
    S.filter = t.dataset.filter;
    $("#grid").innerHTML = gridHtml();
    document.querySelectorAll("#filters button").forEach(b => b.classList.toggle("on", b === t));
  },
  toggle: t => {
    const k = t.dataset.key, card = t.parentElement;
    S.open.has(k) ? S.open.delete(k) : S.open.add(k);
    card.classList.toggle("open", S.open.has(k));
    t.setAttribute("aria-expanded", S.open.has(k));
  },
  copy: t => copy(t.dataset.text, "Command copied"),
  rescan: () => scan(),
  close: () => closeModal(),
  diagnose: async t => {
    const id = Number(t.dataset.app);
    S.diagnosing = id;
    render();
    try {
      const d = await call("diagnose", { appid: id });
      S.diags.unshift(d);
      S.shown[id] = d.id;
      d.findings.filter(f => f.severity !== "info").slice(0, 1).forEach(f => S.open.add(`${f.rule}:${f.appid ?? ""}:${f.title}`));
    } catch {}
    S.diagnosing = null;
    if (S.view === "games" && S.game === id) render();
  },
  "show-diag": t => { const id = Number(t.dataset.app); S.shown[id] = t.dataset.id; S.view = "games"; S.game = id; render(true); },
});

document.addEventListener("click", e => {
  if (e.target.id === "modal") return closeModal();
  const t = e.target.closest("[data-act]");
  if (!t || t.disabled) return;
  ACT[t.dataset.act]?.(t, e);
});
document.addEventListener("input", e => {
  if (e.target.id === "q") { S.query = e.target.value; $("#grid").innerHTML = gridHtml(); }
});
document.addEventListener("change", e => {
  if (e.target.id === "tech") { S.tech = e.target.checked; main.querySelector(".page").classList.toggle("show-tech", S.tech); }
  if (e.target.type === "file" && e.target.files[0]) { FILES[e.target.id]?.(e.target.files[0]); e.target.value = ""; }
});
document.addEventListener("error", e => { if (e.target.tagName === "IMG") e.target.remove(); }, true);
document.addEventListener("keydown", e => {
  if (e.key === "Escape") {
    if (!$("#modal").hidden) return closeModal();
    if (S.game !== null || S.other) { S.game = null; S.other = null; render(true); }
  }
  if (e.key === "/" && S.view === "games" && S.game === null && document.activeElement?.id !== "q") { e.preventDefault(); $("#q")?.focus(); }
});

window.addEventListener("load", async () => {
  setInterval(stamp, 30000);
  render();
  const [diags, repairs, settings, support] = await Promise.all([invoke("diagnoses").catch(() => []), invoke("repairs").catch(() => []), invoke("settings").catch(() => null), invoke("support").catch(() => null)]);
  Object.assign(S, { diags, repairs, settings, support });
  scan();
});
