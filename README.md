# Proton Doctor

Finds out why a Linux game won't run, shows the evidence, and explains how to fix it.

It reads your graphics drivers, Vulkan setup, Steam libraries, Proton prefixes and logs, then sorts what it finds into confirmed problems, likely causes, possible causes and things that need more investigation. Every finding carries the evidence it is based on.

## What it does

- **Overview**: one scan of graphics, Steam, storage and games, with the problems that matter first.
- **My games**: every Steam game with its Proton version, prefix, launch options and state, plus games from Lutris, Heroic and Bottles (native and Flatpak). **Diagnose game** reads its Proton or launcher log and the Steam log of its recent launches, checks its prefix, runner and files, and keeps a history.
- **Launch options**: one-click, undoable switches per game for WineD3D, NVAPI (DLSS), esync/fsync, Proton's Wayland mode, GameMode, gamescope and the Steam overlay.
- **Did it work?**: after a repair, the next launches are compared with the ones before it. A game that closed after 4 seconds and now runs for 20 minutes is shown as looking fixed.
- **Live watch**: while the app is open, it follows Steam's log and the running game's Proton log, and sends a desktop notification when a game closes right after starting or a serious problem shows up.
- **Controllers**: connected controllers, whether Steam can open them, virtual controller access (uinput), Steam's udev rules, and the Xbox adapter and Bluetooth drivers.
- **Storage cleanup**: Proton prefixes and shader caches left behind by uninstalled games, moved to the desktop Trash so they can be restored.
- **ProtonDB**: the game's rating on ProtonDB, only when turned on in Settings.
- **Get help**: a guided bug report for game problems, bugs in Proton Doctor and ideas, with personal details removed. Send it by email, copy it for a forum, or save it, with no GitHub account needed.
- **System health**: CPU, memory, disks, distro, kernel, Wayland or X11, GPUs, kernel and userspace driver versions, Vulkan devices, 32 and 64-bit loaders and drivers, Steam installs, Proton versions and runtimes.
- **Log analyzer**: Proton, Wine, DXVK, VKD3D and Steam logs, split into real problems, harmless noise (hidden and counted) and unrecognised errors.
- **Performance**: live CPU, per-core, GPU, VRAM, memory, swap and pressure-stall readings, plus MangoHud frame-time recordings with average FPS, 1% and 0.1% lows and hitches. Measured facts are kept apart from possible explanations.
- **Repairs**: turn Proton logging or MangoHud recording on and off, reset a shader cache or a Proton prefix, stop forcing a compatibility tool. Each one shows its exact changes, waits for approval, keeps a backup, checks the result and can be undone.
- **Reports**: a Markdown report for GitHub, Reddit, ProtonDB or the Steam forums, with your user name, home folder, host name, Steam account IDs, IP and MAC addresses, emails and token-like strings removed.

## Safety

- Diagnostics are read-only and run without root.
- Nothing is uploaded. The only network request is the ProtonDB lookup, which is off by default and sends nothing but the game's App ID.
- Only a fixed list of programs runs (`nvidia-smi`, `glxinfo`, its own Vulkan probe, `curl` or `wget` for ProtonDB, `notify-send`, and `xdg-open` for a fixed set of links), with fixed or validated arguments. Nothing from a log is ever executed.
- Bug reports are only sent when you choose a way to send them, and you see the full text first.
- Commands that need root are only shown, never run.
- Repairs refuse to run while Steam is open, never delete game files (folders are renamed with a `.pd-backup-<time>` suffix), and say "applied and checked" only after reading the change back.

## Install

### Ubuntu, Debian, Linux Mint, Pop!_OS

Ubuntu 22.04 or newer, Debian 12 or newer.

```
sudo apt install build-essential curl pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
sh packaging/deb.sh
sudo apt install ./target/deb/proton-doctor_1.0.0_amd64.deb
```

The Rust in Ubuntu's own repositories is too old for Tauri 2, so use rustup.

### Fedora, Nobara, Bazzite (in a toolbox)

Fedora 39 or newer.

```
sudo dnf install cargo rust gcc rpm-build desktop-file-utils webkit2gtk4.1-devel gtk3-devel libsoup3-devel javascriptcoregtk4.1-devel
sh packaging/rpm.sh
sudo dnf install ./target/rpm/RPMS/x86_64/proton-doctor-1.0.0-1.*.rpm
```

### Arch and anything else

```
sudo pacman -S --needed base-devel rust webkit2gtk-4.1
sh packaging/install.sh
```

`install.sh` builds and installs into `~/.local` (binary, app menu entry and icon). Set `PREFIX=/usr/local` and run it with sudo for a system-wide install.

Build packages on the distribution they are for. The binary links against that system's glibc and WebKitGTK, so a build from a newer distribution will not start on an older one.

## Command line

```
proton-doctor                  open the app
proton-doctor --scan           print the full system scan as JSON
proton-doctor --diagnose 730   diagnose one game by Steam App ID and print it as JSON
proton-doctor --cleanup        list leftover prefixes and shader caches as JSON
proton-doctor --followups      show whether recent repairs look like they worked
```

## Support email

Set `PD_SUPPORT_EMAIL` when building to enable **Send by email** on the Get help page:

```
PD_SUPPORT_EMAIL=you@example.org cargo build --release
```

Without it, people can still copy or save the report and post it on a forum.

## Supported setups

- Distributions: Arch and derivatives, Ubuntu, Debian and derivatives, Fedora and derivatives, openSUSE. Install hints use the right package manager and package names for each.
- Sessions: Wayland and X11. On NVIDIA, the WebKit DMA-BUF renderer is turned off automatically, so the window is not blank.
- Other launchers: Lutris, Heroic (Epic, GOG, Amazon) and Bottles, native and Flatpak.
- Steam: native (`~/.local/share/Steam`, `~/.steam/debian-installation`), Flatpak and Snap, with every library folder.
- GPUs: NVIDIA (proprietary and nouveau), AMD and Intel.

## Data

Stored in `~/.local/share/proton-doctor`: `diagnoses.json`, `repairs.json`, `reports.json`, `settings.json`, plus `backups/`, `rules/` and `mangohud/`. Saved reports go to `~/Documents/Proton Doctor`.

## Rule packs

Log rules are JSON. Drop a pack into `~/.local/share/proton-doctor/rules/` or import it from Settings. A pattern with the same `id` as a built-in one replaces it.

```json
{
  "name": "My rules",
  "version": "1",
  "description": "What this pack covers",
  "patterns": [
    {
      "id": "my.missing-codec",
      "title": "The game is missing a video codec",
      "severity": "warning",
      "confidence": "likely",
      "area": "game",
      "any": ["Failed to create decoder", "no decoder found"],
      "explanation": "Cutscenes use a codec Proton cannot play.",
      "fixes": [{ "title": "Try Proton Experimental", "steps": ["Pick it in the game's compatibility settings."], "commands": [] }]
    }
  ]
}
```

- `severity`: `critical`, `warning`, `info` or `harmless`. Harmless patterns are counted and hidden.
- `confidence`: `confirmed`, `likely`, `possible` or `investigate`.
- `any`: plain substrings, matched case-sensitively against each line.
- `capture` (optional): `["before", "after"]` takes the text between the two markers and puts it into the title as `{capture}`.
- `repair` (optional): one of the built-in repairs, such as `prefix-reset` or `shader-reset`.
- In `commands`, `APPID` is replaced with the game's App ID. Commands are shown to the user, never run.

## Layout

| Path | What it does |
| --- | --- |
| `core/src/system.rs` | Distro family, kernel, session, CPU, memory, disks, filesystems |
| `core/src/gpu.rs` | Graphics cards from sysfs, driver versions, OpenGL |
| `core/src/vulkan.rs` | Vulkan device probe (in a child process), loaders, driver manifests |
| `core/src/steam.rs` | Steam installs, libraries, games, Proton versions, launch options, cover art |
| `core/src/vdf.rs` | Valve KeyValues reader and writer |
| `core/src/cmd.rs` | The only place external programs run |
| `core/src/engine.rs` | System rules and distro-specific install hints |
| `core/src/logs.rs` | Rule packs, log analysis, log discovery, Steam launch sessions |
| `core/src/diagnose.rs` | Per-game diagnosis and history |
| `core/src/repair.rs` | Plan, apply, verify and undo repairs |
| `core/src/perf.rs` | Live readings and MangoHud analysis |
| `core/src/report.rs` | Markdown reports, bug reports and redaction |
| `core/src/watch.rs` | Live log watching while a game runs |
| `core/src/others.rs` | Lutris, Heroic and Bottles games |
| `core/src/controllers.rs` | Controllers, device access and udev rules |
| `core/src/cleanup.rs` | Leftover prefixes and shader caches, freedesktop Trash |
| `core/src/online.rs` | Opt-in ProtonDB lookup |
| `rules/log-patterns.json` | Built-in log rules |
| `app/` | Tauri shell |
| `ui/` | Interface, plain HTML, CSS and JS |
| `packaging/` | Desktop entry, install script, .deb and .rpm builds |

Run the tests with `cargo test -p pd-core`.

Licensed GPL-3.0-or-later. Instrument Sans is under the SIL Open Font License.
