# Proton Doctor

**Find out why a Linux game won't run, with evidence and reversible fixes.**

Your Linux games are broken. Find out why.

Proton Doctor is a lightweight Linux gaming diagnostic tool built with Rust. It diagnoses Proton, Wine, Vulkan, graphics drivers and game-specific problems, explains each one with the evidence behind it, and offers fixes you can undo.

<p align="center"><img src="docs/screenshots/overview.png" alt="Proton Doctor's overview: two problems found, with graphics, Steam, storage and games checked" width="880"></p>

## Download

Prebuilt packages are on the [Releases page](https://github.com/easyoreo676-coder/proton-doctor/releases/latest). Nothing to compile.

| Your system | Install |
| --- | --- |
| **Arch**, Manjaro, EndeavourOS, CachyOS | `yay -S proton-doctor-bin` (or `paru -S proton-doctor-bin`) |
| **Ubuntu**, Debian, Linux Mint, Pop!_OS | Download [`proton-doctor_amd64.deb`](https://github.com/easyoreo676-coder/proton-doctor/releases/latest/download/proton-doctor_amd64.deb) and open it, or see below |
| **Fedora**, Nobara | `sudo dnf install https://github.com/easyoreo676-coder/proton-doctor/releases/latest/download/proton-doctor.x86_64.rpm` |
| **Steam Deck**, Bazzite, SteamOS, anything else | Download [`Proton_Doctor-x86_64.AppImage`](https://github.com/easyoreo676-coder/proton-doctor/releases/latest/download/Proton_Doctor-x86_64.AppImage), make it executable, run it |

Ubuntu and Debian from a terminal:

```bash
curl -LO https://github.com/easyoreo676-coder/proton-doctor/releases/latest/download/proton-doctor_amd64.deb
```

```bash
sudo apt install ./proton-doctor_amd64.deb
```

AppImage from a terminal:

```bash
curl -LO https://github.com/easyoreo676-coder/proton-doctor/releases/latest/download/Proton_Doctor-x86_64.AppImage
```

```bash
chmod +x Proton_Doctor-x86_64.AppImage && ./Proton_Doctor-x86_64.AppImage
```

On a **Steam Deck**, switch to Desktop Mode, download the AppImage in the browser, then in Dolphin right-click it > Properties > Permissions > *Is executable*, and double-click it. Nothing on the read-only system is touched.

The `.deb` needs Ubuntu 22.04 or Debian 12 or newer, the `.rpm` Fedora 43 or newer. Each release lists SHA-256 checksums in `SHA256SUMS`.

## Who it's for

- **Steam and Proton players** whose game shows a black screen, closes after a few seconds, or stutters, and who want to know why before trying random launch options.
- **Steam Deck and handheld owners** who want answers without a terminal session.
- **People who help others** on r/linux_gaming, ProtonDB and the Steam forums, who need a clean, redacted report instead of a 40,000-line log.

## See it

| | |
| --- | --- |
| <img src="docs/screenshots/diagnosis.png" alt="A game diagnosis: problems found, with the crash, device loss and missing libraries listed by severity and confidence" width="440"><br>**Game diagnosis.** Reads the game's Proton and Steam logs, checks its prefix and files, and ranks what it finds. | <img src="docs/screenshots/repair.png" alt="Repair confirmation dialog listing the exact folder that will be moved and where the backup goes" width="440"><br>**Repair confirmation.** Every fix shows its exact changes first, keeps a backup and can be undone. |
| <img src="docs/screenshots/performance.png" alt="Live CPU, GPU, memory and pressure readings, with measured facts separated from possible explanations" width="440"><br>**Performance monitoring.** Live readings, with measurements kept apart from guesses. | <img src="docs/screenshots/log-analyzer.png" alt="Log analyzer showing a Proton log with 6 problems found and 1,065 harmless messages hidden" width="440"><br>**Log analyzer.** Real problems first, harmless Wine noise counted and hidden. |
| <img src="docs/screenshots/frametimes.png" alt="MangoHud recording analysis with average FPS, 1% and 0.1% lows and a frame-time chart" width="440"><br>**Frame times.** MangoHud recordings with 1% and 0.1% lows and hitches. | <img src="docs/screenshots/system.png" alt="System health page with hardware, operating system, graphics and Vulkan details" width="440"><br>**System health.** Drivers, Vulkan, 32-bit libraries, Steam and storage at a glance. |

Screenshots use sample data. The log and frame-time pages show Proton Doctor's real analysis of a sample Proton log and MangoHud recording. `node tools/screenshots/capture.mjs` regenerates them.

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

## Build from source

Only needed if there is no package for your system, or you want to change the code. Build packages on the distribution they are for: the binary links against that system's glibc and WebKitGTK, so a build from a newer distribution will not start on an older one.

### Ubuntu, Debian, Linux Mint, Pop!_OS

Ubuntu 22.04 or newer, Debian 12 or newer.

```bash
sudo apt install build-essential curl pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev
```

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

```bash
sh packaging/deb.sh && sudo apt install ./target/deb/proton-doctor_*_amd64.deb
```

The Rust in Ubuntu's own repositories is too old for Tauri 2, so use rustup.

### Fedora, Nobara, Bazzite (in a toolbox)

```bash
sudo dnf install cargo rust gcc rpm-build desktop-file-utils webkit2gtk4.1-devel gtk3-devel libsoup3-devel javascriptcoregtk4.1-devel
```

```bash
sh packaging/rpm.sh && sudo dnf install ./target/rpm/RPMS/x86_64/proton-doctor-*.rpm
```

### Arch

`yay -S proton-doctor` builds from source through the AUR. By hand:

```bash
sudo pacman -S --needed base-devel rust webkit2gtk-4.1 && sh packaging/install.sh
```

### Anywhere

`sh packaging/install.sh` builds and installs into `~/.local` (binary, app menu entry and icon). Set `PREFIX=/usr/local` and run it with sudo for a system-wide install. `sh packaging/appimage.sh` builds an AppImage (needs Node.js for the Tauri CLI) and `sh packaging/tarball.sh` a prebuilt tarball.

### Making a release

Bump the version in `app/Cargo.toml`, `core/Cargo.toml`, `app/tauri.conf.json` and `packaging/proton-doctor.spec`, then push a matching tag:

```bash
git tag v1.0.1 && git push origin v1.0.1
```

The [Release workflow](.github/workflows/release.yml) tests the code, builds the `.deb`, AppImage and tarball on Ubuntu 22.04 and the `.rpm` on Fedora, and publishes them with checksums to GitHub Releases. With an `AUR_SSH_PRIVATE_KEY` secret and `AUR_USERNAME` and `AUR_EMAIL` variables set, it also updates `proton-doctor-bin` on the AUR. The PKGBUILDs are in `packaging/aur/`.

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
| `packaging/` | Desktop entry, install script, .deb, .rpm, AppImage, tarball and AUR builds |
| `tools/screenshots/` | Renders the README screenshots from the real interface with sample data |
| `.github/workflows/release.yml` | Builds every package and publishes a release when a tag is pushed |

Run the tests with `cargo test -p pd-core`.

Licensed GPL-3.0-or-later. Instrument Sans is under the SIL Open Font License.
