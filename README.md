<div align="center">

<img src="docs/readme/hero-en.jpg" alt="JG Reboots — get a freshly installed Windows ready in minutes" width="100%">

<p><b>English</b> · <a href="README.es.md">Español</a></p>

<a href="https://github.com/jgr-ry/JG-Reboots/releases/latest"><img src="https://img.shields.io/github/v/release/jgr-ry/JG-Reboots?style=for-the-badge&label=release&color=6a4cf0" alt="Latest release"></a>
<a href="https://github.com/jgr-ry/JG-Reboots/releases"><img src="https://img.shields.io/github/downloads/jgr-ry/JG-Reboots/total?style=for-the-badge&label=downloads&color=2bd2ff" alt="downloads"></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/license-free_to_use-34c759?style=for-the-badge" alt="license"></a>
<a href="https://github.com/jgr-ry/JG-Reboots/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/jgr-ry/JG-Reboots/ci.yml?branch=main&style=for-the-badge&label=CI" alt="CI"></a>
<br>
<img src="https://img.shields.io/badge/Windows-10_%7C_11-0078D6?style=flat-square&logo=windows&logoColor=white" alt="Windows 10 | 11">
<img src="https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri 2">
<img src="https://img.shields.io/badge/Rust-1.85%2B-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.85+">
<img src="https://img.shields.io/badge/Svelte-5-FF3E00?style=flat-square&logo=svelte&logoColor=white" alt="Svelte 5">
<img src="https://img.shields.io/badge/languages-EN_%C2%B7_ES-8a7dff?style=flat-square" alt="languages EN · ES">

<br><br>

<a href="https://github.com/jgr-ry/JG-Reboots/releases/latest"><img src="https://img.shields.io/badge/Download_for_Windows-0078D6?style=for-the-badge&logo=windows&logoColor=white" alt="Download for Windows" height="44"></a>

<p>
<a href="#highlights">Highlights</a> ·
<a href="#install">Install</a> ·
<a href="#features">Every feature</a> ·
<a href="#privacy">Privacy</a> ·
<a href="#build">Build from source</a> ·
<a href="#contributing">Contributing</a>
</p>

</div>

---

**JG Reboots** gets a freshly installed Windows ready for you. Pick your apps, press **Install** and walk away: it installs them one after another, removes what you never asked for, sets Windows up the way you like it, tells you how your disks and drivers are doing and brings your apps' settings back.

It is **free**, made by [JoseGR](https://github.com/jgr-ry) as part of the Astra family, for **Windows 10 and 11**, in English and Spanish. No account, no server, no telemetry. It uses the Windows package manager (winget) that already comes with Windows.

> *You format Windows, open JG Reboots, and minutes later the PC is yours again.*

<a id="highlights"></a>

## ✨ Highlights

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/readme/catalog-en.jpg" alt="203 apps, one click">
<h3>📦 203 apps, one click</h3>
Browsers, office, gaming, design, development, drivers and runtimes in <b>13 categories and 10 ready-made packs</b>. Each winget ID is checked against the official repository.
</td>
<td width="50%" valign="top">
<img src="docs/readme/install-en.jpg" alt="Press Install and walk away">
<h3>⚡ Press Install and walk away</h3>
Live progress per app and overall. If one fails the rest carry on, and every error is <b>explained in plain words</b>, with a log you can open.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/readme/cleanup-en.jpg" alt="Clean up Windows">
<h3>🧹 Clean up Windows</h3>
Sponsored apps, trial antivirus, manufacturer extras, ads and AI. A <b>recommended clean-up</b> you review first; drivers are never ticked.
</td>
<td width="50%" valign="top">
<img src="docs/readme/tweaks-en.jpg" alt="101 tweaks you can undo">
<h3>🎛️ 101 tweaks you can undo</h3>
Explorer, privacy, ads, gaming, performance. JG Reboots <b>remembers how each value was</b> and puts it back when you switch it off.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/readme/inventory-en.jpg" alt="Your PC, checked">
<h3>🩺 Your PC, checked</h3>
Disk life, temperature and SMART with a clear verdict, RAM per slot, screens below their refresh rate, TPM, battery, and <b>which driver is missing</b>.
</td>
<td width="50%" valign="top">
<img src="docs/readme/personalize-en.jpg" alt="A macOS touch">
<h3>🎨 A macOS touch</h3>
24 sounds, 17 sharp cursors and icons in one click. Listen to each sound first, and <b>get your old look back</b> when you remove it.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/readme/recipe-en.jpg" alt="Recipes that survive a restart">
<h3>🧾 Recipes that survive a restart</h3>
Chain apps, tweaks, scripts, restarts and restores in any order. After a restart JG Reboots <b>opens by itself and carries on</b>.
</td>
<td width="50%" valign="top">
<img src="docs/readme/backups-en.jpg" alt="Your settings come back">
<h3>💾 Your settings come back</h3>
Save the settings of 14 apps — VS Code and its extensions, Terminal, OBS, Git… — in one file before you format. <b>Never passwords or keys.</b>
</td>
</tr>
</table>

<a id="install"></a>

## 📥 Install

1. Download **`JG.Reboots_<version>_x64-setup.exe`** from the [latest release](https://github.com/jgr-ry/JG-Reboots/releases/latest).
2. Open it. It installs for your user only (no administrator) and adds WebView2 if your PC lacks it.
3. Pick a pack or your own apps and press **Install**.

> [!NOTE]
> The installer is not code-signed yet, so Windows SmartScreen may warn the first time: choose **More info → Run anyway**.

**Updates:** they install themselves, like in Astra. It checks this repository's releases at start and every 6 hours, downloads the new version in the background and installs it when you're not using the PC, never during an installation. You can turn that off in *Settings › Updates* or press *Install now*. It only accepts installers from here whose size and SHA-256 match what GitHub gives.

**No internet on the new PC?** Download the installers beforehand and take JG Reboots on a USB stick, with everything of yours.

<a id="features"></a>

## 🧭 Every feature

<details open>
<summary><b>Install and organise</b></summary>

| What | What it does |
|---|---|
| **Catalogue** | 203 apps in 13 categories and 10 packs. Apps published only on GitHub come from their official release, with size and SHA-256 checked. |
| **Batch install** | One app at a time, without stopping if one fails; installers that open windows go last. |
| **Your apps at hand** | See where each app went, open it, go to its folder or add a desktop shortcut. |
| **Profiles** | Save, edit, export and import (`.jgr`), or turn one into a recipe. |
| **Recipes** | Apps, tweaks, scripts, restarts and restores in the order you choose, resuming after a restart. |
| **Scripts** | Your own PowerShell or CMD, with or without administrator, with a time limit. |
| **Offline** | Download installers first and use them later, checking their SHA-256. |
| **History and reports** | What was done on each PC, and a before/after report for each install. |

</details>

<details>
<summary><b>Clean, optimise and personalise</b></summary>

| What | What it does |
|---|---|
| **Clean-up** | 107 preinstalled Store apps, trial and manufacturer programs, OneDrive (your files folder stays), telemetry tasks, Windows 11 ads and AI. |
| **Antivirus** | Which one you have and whether it is active, removal of trials, and each brand’s official tool. Microsoft Defender can’t be uninstalled, and the app explains why. |
| **Optimise** | Temporary files, Windows Update, caches, WinSxS and Windows.old, with the space each frees; DISM + SFC repair, disk check, TRIM, network repair, DNS, start-up programs and power plan. |
| **Safety net** | Restore point and a copy of your drivers before you format. |
| **Tweaks** | 101 documented settings with a real effect, always reversible. |
| **macOS theme** | 24 sounds, 17 high-resolution cursors, and icons for This PC, the Recycle Bin and folders. |
| **Optimised Windows** | AtlasOS, ReviOS, tiny11 Builder and others explained with their risks, linking only to their official sites. |

</details>

<details>
<summary><b>Your PC and your copies</b></summary>

| What | What it does |
|---|---|
| **Disks** | Life, temperature, hours, TB written, SMART and NVMe. |
| **Hardware** | TPM, Secure Boot, BitLocker, activation, RAM per slot (warns if XMP is off), screens, network and battery. |
| **Drivers** | Which one is missing, and where to get it. |
| **Backups** | Settings of 14 apps plus your profiles, recipes and scripts in one `.jgrbackup`. |
| **Portable and diagnostics** | Run it from a USB stick; check winget, network, disk and pending restarts. |
| **Look** | Light and dark, Mica on Windows 11, accent colour. |

</details>

<a id="privacy"></a>

## 🔒 Privacy

- **No account, no server, no telemetry.** What it knows about your PC stays on it.
- It goes online to download the apps you choose and to check for updates in this repository.
- **It runs as a normal user** and asks for administrator only for what needs it.
- Backups **never include passwords or keys**.
- It does not host or download Windows images.

<a id="build"></a>

## 🛠️ Build from source

You need: [Rust](https://rustup.rs) 1.85+, [Node.js](https://nodejs.org) 22 and, on Windows, *Visual Studio Build Tools* with “Desktop development with C++”.

```sh
npm ci
npm run dev                 # just the interface, in the browser, with a sample PC
npx tauri dev               # the app (Windows)
npx tauri build             # installer (target/release/bundle/nsis)
cargo test --workspace      # engine tests
npm run check && npm test   # interface checks
```

<details>
<summary><b>Project layout</b></summary>

```
crates/jgrcore   the engine: catalogue, profiles, winget, step queue, tweaks, backups, history…
crates/jgrapp    the desktop app (Tauri 2): commands, elevation, updates
ui/              the interface (Svelte 5 + TypeScript)
catalog/         apps, tweaks, unwanted programs, maintenance tasks and what to back up, as JSON
assets/themes    the macOS theme
tools/release    publishing a version
docs/            PLAN.md (roadmap and decisions) and API.md (interface ↔ engine)
```

</details>

In the browser, any screen opens from the URL, for example `#view=catalog&cat=gaming&select=steam,discord` or `#install=chrome,vlc,steam&theme=dark`. To publish a version, see [tools/release](tools/release/README.md) (in Spanish).

<a id="contributing"></a>

## 🤝 Contributing

Bug reports and ideas are very welcome: open an [issue](https://github.com/jgr-ry/JG-Reboots/issues) and say which version you use, what you did and what you expected. The source is here to be read, but it is not open source, so please open an issue before writing any code.

If JG Reboots is useful to you, a ⭐ on the repository helps others find it.

## 📄 License

© 2026 JoseGR. All rights reserved. JG Reboots is **free to install and use**, for personal or professional work; its source code may not be copied or redistributed. See [LICENSE](LICENSE). The theme’s cursors come from [apple_cursor](https://github.com/ful1e5/apple_cursor) (GPL-3.0).

<div align="center">
<br>
<img src="ui/public/icon.svg" width="56" alt="">
<br>
<sub>Made with care by <a href="https://github.com/jgr-ry">JoseGR</a> · Part of the family of <a href="https://github.com/jgr-ry/Astra">Astra</a>. App and brand names belong to their owners; JG Reboots is not affiliated with them.</sub>
</div>
