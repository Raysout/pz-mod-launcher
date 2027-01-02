# PZ Mod Manager (Windows / Build 42 / Co-op Fork)

[Русский](README.md) | **English** | [Español](README.es.md)

A mod manager for **Project Zomboid (Build 42)** built with Rust + Slint 1.19.1, tailored for co-op multiplayer hosts, **Project Viewpoint**, and **ZombieBuddy**.

This is a personal fork of [Ledezma28-1/pz-mod-launcher](https://github.com/Ledezma28-1/pz-mod-launcher) (MIT) featuring the **Knox Bunker** dark theme, full Russian localization (`ru` / `en` / `es`), host multiplayer world backups, categorized Workshop browsing, co-op readiness checks, and a redesigned Library. Upstream auto-updates and GitHub release polling are permanently disabled.

![Home: active profile hero card, statuses, world backup date, and Workshop strip](screenshots/home.png)

## What's new in this fork

- **Knox Bunker theme & full Russian localization (`ru` / `en` / `es`)**:
  - Dark Zomboid-inspired theme enabled by default (all original palettes remain available in Settings).
  - Complete Russian translation with proper Slavic pluralization (`1 мод / 2 мода / 5 модов`).
  - Streamlined sidebar (`Play`: Home, profiles, Workshop; `Manage`: Library, Saves; bottom `Settings` with dedicated ZombieBuddy, Game installation, and Help cards).
- **Redesigned Home & 5-tab Profile**:
  - Featured Active Profile Hero Card on Home (`Play`, `Open profile`, mod count, conflicts, ZombieBuddy badge, latest world backup date, and session changes summary) + Other Profiles grid and compact Workshop strip.
  - Profile tabs consolidated into 5 groups without losing any features: **Mods**, **Maps**, **Server** (`Sandbox` | `Export & Share`), **Check** (`Conflicts` | `Console & Diagnostics`), **Performance**, plus a dedicated `⚙` button for Profile Settings.
- **Host multiplayer world backups & "What changed"**:
  - Automatic post-session and manual backups of local host worlds (`Saves/Multiplayer/<name>`, `<name>_player`, `db/<name>.db`, `Server/<name>*`) while skipping remote server caches.
  - Restoring always creates a brand-new host world under a new name and never overwrites existing saves or server configs.
  - Records a snapshot after each clean session (`last-good-session.json`) and shows added, removed, updated, or reordered mods before your next launch.
- **Workshop overhaul**:
  - Collapsible category sidebar grouped by theme (explaining Steam's AND-tag behavior), quick `Build` (`B42`/`B41`/`B40`), `Multiplayer`, and `ZombieBuddy` (dependency-based) filters.
  - Local **Favorites (`★`)** and custom collections (`workshop-lists.json`), status badges (`In profile`, `Installed`, `Subscribed`, `ZB`), and automatic filtering of banned items.
- **Viewpoint + Multiplayer & Play with Friends**:
  - **Viewpoint + MP** Workshop section backed by an editable JSON catalog (`%APPDATA%\PZModManager\viewpoint-catalog.json`), one-click preset installation into a new profile with dependencies, and verified IDs (`Project Viewpoint 3809306528`, `ZombieBuddy 3619862853`).
  - **With friends** button in Profile: runs a pre-play readiness check (blocking errors cannot be bypassed; warnings require explicit confirmation) with session diff and latest backup status.
  - **Compare with a friend (`.pzprofile`)** and copyable **Friend setup guide** (Steam links + mandatory ZombieBuddy steps for every player) under `Server → Export & Share`.
- **Library overhaul**:
  - **Cards / Table** toggle with disk size column and sort-by-size.
  - Docked right Detail Panel on wide windows (responsive overlay on narrow windows) showing metadata, folder path, profile usage, description, and quick actions.
  - Download queue with live aggregate item & byte progress bar.
  - **"What to remove"** cleanup mode listing mods unused across all profiles, total reclaimable disk space (deduplicating multi-mod Workshop packages), and confirmation-gated batch removal (local mods go to the **Windows Recycle Bin**).

## Download & Installation

Download the Windows NSIS installer from [Releases](https://github.com/Raysout/pz-mod-launcher/releases/latest) (when published) or build locally below.

> **Before first launch:** this fork shares `%USERPROFILE%\PZModManager` and `%APPDATA%\PZModManager` with upstream PZ Mod Manager. Back up those folders before trying the fork.

## What it touches on your PC

- **Game folder**: modified only when installing, updating, or uninstalling ZombieBuddy from the app (files are backed up with SHA-256 beforehand). Never edits `ProjectZomboid64.json` or `ProjectZomboid64.bat`; passes `-agentlib:zbNative` on launch for Java profiles.
- **Steam**: loads the game's `steam_api64.dll` (App ID `108600`) for Workshop integration and reads `loginusers.vdf`, `localconfig.vdf`, avatar cache, and the Windows Steam registry path read-only.
- **Own folders**: profiles in `%USERPROFILE%\PZModManager\perfiles`; settings, local lists (`workshop-lists.json`, `viewpoint-catalog.json`), and logs in `%APPDATA%\PZModManager`.
- **Saves**: copies single-player saves and local host multiplayer worlds to `%USERPROFILE%\PZModManager\copias-partidas`. Restoring always creates a new copy under a new name.
- **Local mods**: removing a local mod moves it to the **Windows Recycle Bin**.
- **GPU selection**: when a profile selects a discrete or integrated GPU, the app writes the standard Windows Graphics Settings preference (`HKCU\Software\Microsoft\DirectX\UserGpuPreferences`) for `jre64\bin\java.exe` before launching the game.
- **Network**: communicates only with Steam (via the running Steam client) and Workshop image hosts. **GitHub update checks, auto-installers, and telemetry are permanently disabled.**

## Building

Requires stable [Rust](https://rustup.rs) and Visual Studio C++ Build Tools (Windows SDK). Building the Java performance meter and installer also requires **JDK 25** and **Node.js**.

```powershell
# Fast iterative dev / demo mode (Slint live preview, ~10-25s incremental)
$env:SLINT_LIVE_PREVIEW = "1"
cd native
cargo run --features "demo,live" -- --demo --lang en
```

```powershell
# Full release build & Windows NSIS installer
sh meter/build.sh
cargo test
cd native
cargo build --release
cd ..
npm ci
sh native/tools/pack.sh
```

The installer is output to `native/target/release/bundle/nsis/`.

## Credits & License

- Original project: [Ledezma28-1/pz-mod-launcher](https://github.com/Ledezma28-1/pz-mod-launcher).
- ZombieBuddy: [zed-0xff/ZombieBuddy](https://github.com/zed-0xff/ZombieBuddy).
- Not affiliated with The Indie Stone or the author of ZombieBuddy.

Licensed under **MIT** — see [LICENSE](LICENSE), except:
- `native/vendor`: Slint crates under their respective licenses (`LICENSES` inside each crate).
- `native/ui/icons`: [Lucide](https://lucide.dev) icons under the ISC license ([text](native/ui/icons/LICENSE)).

<a href="https://slint.dev"><img src="https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png" alt="Made with Slint" width="120"></a>
