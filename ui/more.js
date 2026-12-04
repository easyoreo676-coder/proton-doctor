const LAUNCHER = { lutris: "Lutris", heroic: "Heroic", bottles: "Bottles" };
const TIER = { platinum: "Platinum", gold: "Gold", silver: "Silver", bronze: "Bronze", borked: "Borked", native: "Native", pending: "Pending" };
const TIER_TONE = { platinum: "ok", gold: "ok", silver: "warning", bronze: "warning", borked: "critical" };
const CLEAN = { prefix: "Proton prefix", shader: "Shader cache", backup: "Backup from a Proton Doctor repair" };
const FOLLOW = { fixed: "ok", "not-fixed": "critical", unclear: "warning", ran: "", waiting: "" };

const others = () => S.snap?.others ?? [];
const otherKey = o => `${o.source}:${o.id}`;
const appName = id => games().find(g => g.appid === id)?.name ?? `App ${id}`;

function otherTile(o) {
  return `<button class="tile" data-act="other" data-key="${esc(otherKey(o))}">
    <div class="cover"><span>${esc(o.name.length > 26 ? o.name.slice(0, 24) + "…" : o.name)}</span></div>
    <b title="${esc(o.name)}">${esc(o.name)}</b><small>${LAUNCHER[o.source]}${o.flatpak ? " (Flatpak)" : ""}</small></button>`;
}

function otherView(o) {
  if (!o) { S.other = null; return gamesView(); }
  const key = otherKey(o);
  const hist = S.diags.filter(d => d.key === key);
  const d = hist.find(x => x.id === S.shown[key]) ?? hist[0];
  const busy = S.diagnosing === key;
  return `<div class="page"><button class="back" data-act="back"><svg><use href="#i-back"/></svg>My games</button>
    <h1>${esc(o.name)}</h1>
    <div class="state"><span class="dot ${o.runner_present === false ? "critical" : ""}"></span>${LAUNCHER[o.source]}${o.flatpak ? " (Flatpak)" : ""}</div>
    <div class="actions"><button class="primary${busy ? " spin" : ""}" data-act="diagnose-other" data-key="${esc(key)}" ${busy ? "disabled" : ""}>${busy ? `<svg><use href="#i-refresh"/></svg>Diagnosing…` : d ? "Diagnose again" : "Diagnose game"}</button>
      <p>Checks the game's Wine or Proton version, prefix and files, reads the launcher's logs, and adds the system checks. Nothing is changed.</p></div>
    ${d ? diagView(d) : ""}
    <section class="sec"><dl class="facts">
      <dt>Launcher</dt><dd>${LAUNCHER[o.source]}${o.flatpak ? " <small>Flatpak</small>" : ""}</dd>
      <dt>Runs with</dt><dd>${o.runner_present === false ? `<span class="dot critical"></span>` : ""}${esc(o.runner ?? "Unknown")}${o.runner_present === false ? ` <small>not installed</small>` : ""}</dd>
      ${o.prefix ? `<dt>Wine prefix</dt><dd><span class="mono">${esc(o.prefix)}</span></dd>` : ""}
      ${o.exe ? `<dt>Program</dt><dd><span class="mono">${esc(o.exe)}</span></dd>` : ""}
      ${o.install_dir ? `<dt>Install folder</dt><dd><span class="mono">${esc(o.install_dir)}</span></dd>` : ""}
      <dt>Logs</dt><dd>${o.logs.length ? o.logs.map(l => `<span class="mono">${esc(l)}</span>`).join("<br>") : "None found"}</dd>
    </dl></section>
    <section class="sec"><div class="sec-head"><h2>Diagnosis history</h2></div>
      ${hist.length ? `<div class="rows">${hist.map(x => `<button class="row${d && x.id === d.id ? " on" : ""}" data-act="show-other-diag" data-id="${esc(x.id)}" data-key="${esc(key)}"><b>${esc(when(x.at))}</b><span class="tag ${VERDICT[x.verdict][0]}">${VERDICT[x.verdict][1]}</span><span class="sub">${plural(x.findings.length, "finding", "findings")}</span></button>`).join("")}</div>` : `<p class="sub">No diagnoses yet.</p>`}
    </section></div>`;
}

function launchTools(g) {
  const opts = need("opts_" + g.appid, "launch_opts", { appid: g.appid });
  if (opts === null) return `<p class="sub">Reading launch options…</p>`;
  if (opts.error) return `<p class="sub">${esc(opts.error)}</p>`;
  return opts.map(o => `<button class="tool opt${o.on ? " on" : ""}" data-act="plan" data-kind="opt-${o.on ? "off" : "on"}:${o.id}" data-app="${g.appid}" title="${esc(o.summary)}"><i></i><span>${esc(o.label)}${o.missing ? ` <small>${esc(o.missing)} not installed</small>` : ""}</span></button>`).join("");
}

function protondbBox(g) {
  const online = S.settings?.online;
  if (!online) return `<div class="pdb"><div><b>ProtonDB</b><p class="sub">See how this game runs for other players. Turn on online lookups in Settings to show the rating here.</p></div><button class="ghost small" data-act="link" data-kind="protondb" data-app="${g.appid}">Open ProtonDB</button></div>`;
  const r = need("pdb_" + g.appid, "protondb", { appid: g.appid });
  const body = r === null ? `<p class="sub">Asking ProtonDB…</p>`
    : r.error ? `<p class="sub">${esc(r.error)}</p>`
    : !r.tier ? `<p class="sub">ProtonDB has no reports for this game yet.</p>`
    : `<p><span class="tag ${TIER_TONE[r.tier] ?? ""}">${TIER[r.tier] ?? esc(r.tier)}</span> from ${plural(r.reports, "report", "reports")}${r.trending && r.trending !== r.tier ? `, recently ${TIER[r.trending] ?? esc(r.trending)}` : ""}</p><p class="sub">Which Proton version and launch options worked is listed in the reports on ProtonDB.</p>`;
  return `<div class="pdb"><div><b>ProtonDB</b>${body}</div><button class="ghost small" data-act="link" data-kind="protondb" data-app="${g.appid}">Open ProtonDB</button></div>`;
}

function followFor(id) {
  const f = (S.followups ?? []).find?.(x => x.id === id);
  return f ? `<p class="follow ${FOLLOW[f.status] ?? ""}">${esc(f.text)}</p>` : "";
}

function gameRepairs(g) {
  need("followups", "followups");
  const list = S.repairs.filter(r => r.plan.appid === g.appid && !r.undone_at && !/^(proton-log|mangohud)/.test(r.plan.kind));
  if (!list.length) return "";
  return `<section class="sec"><div class="sec-head"><h2>Did the fixes work?</h2><p>Compared with how long the game ran before and after each change</p></div>
    <div class="rows">${list.map(r => `<div class="row static"><div><b>${esc(r.plan.title)}</b><span class="sub">${esc(when(r.at))}</span>${followFor(r.id)}</div><button class="ghost small" data-act="undo" data-id="${esc(r.id)}">Undo</button></div>`).join("")}</div></section>`;
}

function cleanupHtml() {
  const items = S.cleanup;
  const sel = S.cleanSel ?? new Set();
  const total = (items ?? []).filter(i => sel.has(i.path)).reduce((n, i) => n + i.bytes, 0);
  return `<section class="sec"><div class="sec-head"><h2>Storage cleanup</h2>${items ? `<button class="link" data-act="clean-scan">Scan again</button>` : ""}</div>
    <p class="lede">Proton prefixes and shader caches left behind by games you uninstalled. Selected folders go to your Trash, so you can still restore them.</p>
    ${items === undefined ? `<div class="actions"><button class="ghost" data-act="clean-scan">Find leftovers</button></div>`
      : items === null ? `<p class="sub">Measuring folders…</p>`
      : !items.length ? `<div class="clear">Nothing left behind. Every prefix and shader cache belongs to an installed game.</div>`
      : `<div class="rows">${items.map(i => `<label class="row clean"><input type="checkbox" data-act="clean-pick" data-path="${esc(i.path)}" ${sel.has(i.path) ? "checked" : ""}>
          <div><b>${i.appid ? `App ${i.appid}` : "Unknown app"} <span class="sub">${CLEAN[i.kind]}</span></b><span class="sub mono-wrap">${esc(i.path)}</span>
          ${i.saves ? `<span class="warn-line">May contain save games that are not in Steam Cloud</span>` : ""}${i.kind === "backup" ? `<span class="warn-line">Undo for that repair stops working once this is gone</span>` : ""}</div>
          <b class="size">${size(i.bytes)}</b>${i.appid ? `<button class="ghost small" data-act="link" data-kind="store" data-app="${i.appid}">Which game?</button>` : ""}</label>`).join("")}</div>
        <div class="actions"><button class="primary" data-act="clean-trash" ${sel.size ? "" : "disabled"}>Move ${sel.size ? `${plural(sel.size, "folder", "folders")}, ${size(total)},` : "selected"} to Trash</button><p>Space is freed when you empty the Trash.</p></div>`}
  </section>`;
}

function controllersPanel(s) {
  const c = s.controllers;
  if (!c) return "";
  const rows = c.devices.map(d => [esc(d.name), `${d.bus}${d.hidraw.length ? `, ${d.hidraw_ok ? "Steam can open it" : `<span class="dot warning"></span>Steam cannot open it`}` : ""}${d.joystick ? ", seen as a joystick" : ""}`]);
  return `<section class="panel wide"><h2>Controllers</h2>${facts([
    ...(rows.length ? rows : [["Connected", "No controllers found. Plug one in and rescan."]]),
    ["Virtual controllers", c.uinput === null ? `<span class="dot muted"></span>uinput is not loaded` : c.uinput ? "Allowed" : `<span class="dot warning"></span>Not allowed`],
    ["Steam udev rules", c.rules.length ? c.rules.map(r => `<span class="mono">${esc(r)}</span>`).join("<br>") : `<span class="dot ${rows.length ? "warning" : "muted"}"></span>Not installed`],
    c.modules.length && ["Drivers loaded", esc(c.modules.join(", ")), true],
  ])}</section>`;
}

const HELP_KINDS = [["game", "A game doesn't work"], ["app", "Bug in Proton Doctor"], ["idea", "Idea or request"]];

function helpView() {
  const sup = S.support ?? {};
  const h = S.help ??= { kind: "game", what: "", tried: "", contact: "", diagnosis: S.diags[0]?.id ?? "", system: true };
  const d = S.helpDraft;
  return `<div class="page"><h1>Get help</h1><p class="lede">Describe what went wrong. Proton Doctor adds the technical details, removes personal information, and shows you everything before it goes anywhere. You do not need a GitHub account.</p>
    <section class="sec form">
      <div class="seg-ctl">${HELP_KINDS.map(([k, l]) => `<button data-act="help-kind" data-kind="${k}" class="${h.kind === k ? "on" : ""}">${l}</button>`).join("")}</div>
      ${h.kind === "game" ? `<label><b>Which game</b><select class="select" data-help="diagnosis"><option value="">No diagnosis, just my system</option>${S.diags.map(x => `<option value="${esc(x.id)}" ${h.diagnosis === x.id ? "selected" : ""}>${esc(x.game)}, diagnosed ${esc(when(x.at))}</option>`).join("")}</select>
        ${S.diags.length ? "" : `<span class="sub">Diagnose the game in My games first. The diagnosis is the most useful part of the report.</span>`}</label>` : ""}
      <label><b>${h.kind === "idea" ? "What would you like Proton Doctor to do?" : "What happened?"}</b><textarea data-help="what" rows="4" placeholder="${h.kind === "idea" ? "Describe the feature and why it would help" : "For example: the game shows a black screen for a few seconds, then closes"}">${esc(h.what)}</textarea></label>
      ${h.kind === "idea" ? "" : `<label><b>What have you tried?</b><textarea data-help="tried" rows="3" placeholder="Other Proton versions, launch options, reinstalling…">${esc(h.tried)}</textarea></label>`}
      <label><b>How can someone reach you?</b><input data-help="contact" value="${esc(h.contact)}" placeholder="Email, Discord or Reddit name. Leave empty to stay anonymous" autocomplete="off"><span class="sub">This is the only personal detail that stays in the report, and only if you fill it in.</span></label>
      ${h.kind === "idea" ? "" : `<label class="setting"><input type="checkbox" data-help="system" ${h.system ? "checked" : ""}><div><b>Include system details</b><p class="sub">Graphics card, drivers, Vulkan, distribution and Steam setup. Helpers almost always ask for these.</p></div></label>`}
      <div class="actions"><button class="primary${S.helpBusy ? " spin" : ""}" data-act="help-build" ${h.what.trim() && !S.helpBusy ? "" : "disabled"}>${S.helpBusy ? `<svg><use href="#i-refresh"/></svg>Preparing…` : "Preview report"}</button><p>${h.what.trim() ? "Nothing is sent until you choose how to send it." : "Describe the problem first."}</p></div>
    </section>
    ${d ? `<section class="sec"><h2>Your report</h2>
      <div class="redact ${d.redacted ? "" : "off"}">${d.redacted ? (d.redactions.length ? `Removed: ${d.redactions.map(r => `${esc(r.kind)} (${r.count})`).join(", ")}.` : "No personal details were found to remove.") : "Redaction is off in Settings. Read the report carefully before sending it."}</div>
      <pre class="preview">${esc(d.text)}</pre>
      <div class="send">
        ${sup.email ? `<div class="way"><b>Send by email</b><p class="sub">Opens your email app with the report filled in. Long reports are saved as a file for you to attach.</p><button class="primary" data-act="help-mail">Open email</button></div>`
          : `<div class="way"><b>Send by email</b><p class="sub">This build has no support address. Builders set it with PD_SUPPORT_EMAIL.</p></div>`}
        <div class="way"><b>Post it on a forum</b><p class="sub">Copy the report and paste it into a new post.</p><button class="ghost" data-act="help-copy">Copy report</button></div>
        <div class="way"><b>Keep a copy</b><p class="sub">Saves a Markdown file in your Documents folder.</p><button class="ghost" data-act="help-save">Save as file</button></div>
      </div></section>` : ""}
    <section class="sec"><div class="sec-head"><h2>Where to ask</h2><p>Friendly places that know Proton well</p></div>
      <div class="rows">
        <div class="row static"><div><b>r/linux_gaming</b><span class="sub">Large Reddit community. Paste the report into a new post.</span></div><button class="ghost small" data-act="link" data-kind="reddit">Open</button></div>
        <div class="row static"><div><b>Steam for Linux forum</b><span class="sub">Valve's own discussion board for Linux and Proton.</span></div><button class="ghost small" data-act="link" data-kind="steamforum">Open</button></div>
        ${(() => { const g = S.diags.find(x => x.id === h.diagnosis); return h.kind === "game" && g?.appid ? `<div class="row static"><div><b>ProtonDB page for ${esc(g.game)}</b><span class="sub">What worked for other players, and a place to add your own report.</span></div><button class="ghost small" data-act="link" data-kind="protondb" data-app="${g.appid}">Open</button></div>` : ""; })()}
      </div></section></div>`;
}

function liveBanner(appid) {
  const ev = S.live.filter(e => appid == null || e.appid === appid);
  if (!ev.length) return "";
  const last = ev[ev.length - 1];
  const running = last.kind !== "stopped" && last.kind !== "short";
  const shown = ev.slice(-4).reverse();
  return `<section class="live${running ? " on" : ""}"><div class="sec-head"><h2>${running ? `Watching ${esc(appName(last.appid))}` : "Last game session"}</h2><button class="link" data-act="live-clear">Clear</button></div>
    ${shown.map(e => `<div class="ev ${esc(e.severity)}"><b>${esc(appid == null ? `${appName(e.appid)}: ${e.title}` : e.title)}</b><span class="sub">${esc(e.text)} ${esc(ago(e.at))}</span></div>`).join("")}
    ${!running && (last.kind === "short" || ev.some(e => e.kind === "finding")) ? `<div class="actions"><button class="ghost small" data-act="game" data-app="${last.appid}">Open ${esc(appName(last.appid))}</button></div>` : ""}</section>`;
}

async function pollLive() {
  try {
    const ev = await invoke("live", { since: S.liveSeq });
    if (!ev.length) return;
    S.liveSeq = ev[ev.length - 1].seq;
    S.live.push(...ev);
    S.live = S.live.slice(-30);
    const alert = ev.filter(e => e.kind === "short" || e.kind === "finding").pop();
    if (alert) toast(`${appName(alert.appid)}: ${alert.title}`, alert.severity === "critical" || alert.kind === "short");
    if (ev.some(e => e.kind === "stopped" || e.kind === "short")) { S.followups = undefined; }
    if (S.view === "overview" || (S.view === "games" && S.game != null)) render();
  } catch {}
}
setInterval(pollLive, 3000);

Object.assign(ACT, {
  other: t => { S.view = "games"; S.game = null; S.other = t.dataset.key; render(true); },
  "diagnose-other": async t => {
    const key = t.dataset.key;
    S.diagnosing = key;
    render();
    try { const d = await call("diagnose_other", { key }); S.diags.unshift(d); S.shown[key] = d.id; } catch {}
    S.diagnosing = null;
    render();
  },
  "show-other-diag": t => { S.shown[t.dataset.key] = t.dataset.id; S.view = "games"; S.game = null; S.other = t.dataset.key; render(true); },
  link: t => call("open_link", { kind: t.dataset.kind, appid: t.dataset.app ? Number(t.dataset.app) : null }).catch(() => {}),
  "clean-scan": async () => {
    S.cleanup = null; S.cleanSel = new Set(); render();
    try { S.cleanup = await call("cleanup_scan"); } catch { S.cleanup = undefined; }
    render();
  },
  "clean-pick": t => {
    S.cleanSel ??= new Set();
    t.checked ? S.cleanSel.add(t.dataset.path) : S.cleanSel.delete(t.dataset.path);
    render();
  },
  "clean-trash": () => {
    const paths = [...S.cleanSel];
    const risky = S.cleanup.filter(i => S.cleanSel.has(i.path) && i.saves).length;
    confirmBox(`Move ${plural(paths.length, "folder", "folders")} to the Trash?`, `${risky ? `${plural(risky, "of them may contain", "of them may contain")} save games. ` : ""}You can restore everything from your Trash until you empty it.`, "Move to Trash", async () => {
      const res = await call("cleanup_trash", { paths });
      const bad = res.filter(r => !r.ok);
      toast(bad.length ? `${bad.length} could not be moved: ${bad[0].error}` : `Moved ${plural(res.length, "folder", "folders")} to the Trash`, bad.length > 0);
      S.cleanup = S.cleanup.filter(i => !res.some(r => r.ok && r.path === i.path));
      S.cleanSel = new Set();
      render();
    });
  },
  "help-kind": t => { S.help.kind = t.dataset.kind; S.helpDraft = null; render(); },
  "help-build": async () => {
    S.helpBusy = true; render();
    const h = S.help;
    try {
      S.helpDraft = await call("bug_build", { bug: { kind: h.kind, what: h.what, tried: h.kind === "idea" ? "" : h.tried, contact: h.contact, diagnosis: h.kind === "game" && h.diagnosis ? h.diagnosis : null, system: h.kind !== "idea" && h.system, errors: S.errors.map(e => `${new Date(e.at).toLocaleString()}: ${e.msg}`) } });
    } catch {}
    S.helpBusy = false; render();
  },
  "help-mail": async () => {
    try {
      const saved = await call("bug_email", { title: S.helpDraft.title, text: S.helpDraft.text });
      toast(saved ? `Report saved to ${saved}. Attach it to the email.` : "Opened your email app");
    } catch {}
  },
  "help-copy": () => copy(S.helpDraft.text, "Report copied. Paste it into your post."),
  "help-save": async () => { try { const r = await call("report_save", { title: S.helpDraft.title, text: S.helpDraft.text }); toast(`Saved to ${r.path}`); S.saved = undefined; } catch {} },
  "live-clear": () => { S.live = []; render(); },
});

document.addEventListener("input", e => {
  const k = e.target.dataset?.help;
  if (!k || !S.help) return;
  S.help[k] = e.target.type === "checkbox" ? e.target.checked : e.target.value;
  if (k === "what") {
    const b = main.querySelector('[data-act="help-build"]');
    if (b) b.disabled = !S.help.what.trim() || S.helpBusy;
  }
});
document.addEventListener("change", e => {
  const k = e.target.dataset?.help;
  if (k === "diagnosis" || k === "system") { S.help[k] = e.target.type === "checkbox" ? e.target.checked : e.target.value; render(); }
});

VIEWS.help = helpView;
