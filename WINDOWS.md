# Windows build — create an `.msi` installer

---

## Quick start (if the prerequisites are already installed)

Open **PowerShell** in the project folder:

```powershell
bun install
bunx tauri build --bundles msi
```

The Bible database is bundled automatically (see step 3), so the resulting MSI
is fully self-contained — no extra files to copy.

The installer appears in:

```
src-tauri\target\release\bundle\msi\
```

---

## 1. Install the prerequisites (once)

Run these in an **Administrator PowerShell**. Restart the terminal afterwards.

```powershell
# Git (skip if you already have it)
winget install --id Git.Git -e

# Visual Studio Build Tools — the MSVC compiler and Windows SDK
winget install --id Microsoft.VisualStudio.2022.BuildTools -e

# Rust (rustup)
winget install --id Rustlang.Rustup -e

# WebView2 runtime (preinstalled on most Win10/11; harmless if present)
winget install --id Microsoft.EdgeWebView2Runtime -e

# Python 3 — optional; only needed if you want to re-import Bible text
winget install --id Python.Python.3.12 -e
```

Then install the **C++ workload** (Rust needs `link.exe`):

1. Open **Visual Studio Installer** from the Start menu.
2. Next to **Build Tools 2022**, click **Modify**.
3. Tick **Desktop development with C++** (this includes MSVC and the Windows SDK).
4. Click **Install**.

Set Rust to the MSVC toolchain:

```powershell
rustup default stable-x86_64-pc-windows-msvc
rustc -V
cargo -V
```

Install **Bun** (the project's package manager):

```powershell
powershell -ExecutionPolicy Bypass -c "irm bun.sh/install.ps1 | iex"
```

Close and reopen PowerShell, then check:

```powershell
bun -V
```

> If `winget` says the WebView2 package id is unknown, download the
> **Evergreen WebView2 Runtime** installer from Microsoft and run it.

---

## 2. Get the code and install dependencies

```powershell
git clone <your-repo-url> anotes
cd anotes
bun install
```

(If you downloaded a ZIP instead, extract it and open PowerShell in the folder
that contains `package.json`.)

---

## 3. The Bible database ships with the app (nothing to do)

`bibles.sqlite` (~73 MB, 12 English + Swahili versions) is bundled **inside the
MSI** as a Tauri resource:

```
src-tauri\resources\bibles.sqlite
```

Before building, confirm that file is present (it is part of the project, not
generated):

```powershell
dir src-tauri\resources\bibles.sqlite
```

If it is missing, copy it from a machine that already has it — everything else
is automatic.

On **first launch** the app copies it to the per-user data folder:

```
%APPDATA%\com.amaniadam.anotes\bibles.sqlite
```

You will see this in the app's console output when it happens:

```
[bible] installed bundled database from ...\resources\bibles.sqlite
```

The first window may take a second or two longer while the copy happens; every
later launch reads the existing file directly.

**An existing database is never overwritten.** If
`%APPDATA%\com.amaniadam.anotes\bibles.sqlite` is already there (for example
from a previous install or a manual copy), the app uses it as-is. That makes it
safe to update the app without losing a custom database.

> The database is stored outside the install directory, so uninstalling the app
> leaves your Bible text and settings behind.

### Optional: use a different / custom database

Only needed if you want more versions or your own text.

**A — copy a prepared database.** Do this *before* first launch, or replace the
auto-installed one while the app is closed:

```powershell
# app must be closed
Copy-Item "C:\path\to\bibles.sqlite" "$env:APPDATA\com.amaniadam.anotes\bibles.sqlite" -Force
```

**B — import fresh from eBible (needs internet + Python).**

```powershell
New-Item -ItemType Directory -Force "$env:APPDATA\com.amaniadam.anotes" | Out-Null
python bibles\import_ebible.py --out "$env:APPDATA\com.amaniadam.anotes\bibles.sqlite"
```

This downloads the redistributable **English** and **Swahili** versions from
eBible.org (it takes a while; downloads are cached in
`%USERPROFILE%\.cache\anotes-bibles`).

To import only a few versions, pass their eBible ids:

```powershell
python bibles\import_ebible.py --out "$env:APPDATA\com.amaniadam.anotes\bibles.sqlite" --only eng-kjv swhonen
```

If you also have Zefania/XML Bibles, put the `.xml` files in `tr\` and run:

```powershell
python bibles\import_zefania.py --dir tr --out "$env:APPDATA\com.amaniadam.anotes\bibles.sqlite"
```

No `pip install` is needed — the importers use only the Python standard library.
Restart the app after importing so it picks up the database.

> If `python` is not recognised, use the Windows launcher instead:
> `py -3 bibles\import_ebible.py --out "$env:APPDATA\com.amaniadam.anotes\bibles.sqlite"`

---

## 4. Build the MSI

Run this from the project root (the folder containing `package.json`):

```powershell
bunx tauri build --bundles msi
```

If `bunx` is not recognised, use the local CLI directly:

```powershell
.\node_modules\.bin\tauri.cmd build --bundles msi
```

What happens:

- Tauri runs `bun run build` for the frontend (from `tauri.conf.json`).
- It compiles Rust in **release** mode. The first build takes roughly
  **10–25 minutes**; later builds are much faster.
- It downloads the WiX toolset the first time (internet required).
- The MSI is written to:

```
src-tauri\target\release\bundle\msi\
```

List it with:

```powershell
dir src-tauri\target\release\bundle\msi\*.msi
```

Expected name: `anotes_0.1.0_x64_en-US.msi`.

---

## 5. Install

```powershell
msiexec /i "src-tauri\target\release\bundle\msi\anotes_0.1.0_x64_en-US.msi"
```

Or double-click the `.msi`.

- The installer is **unsigned**, so SmartScreen will warn:
  click **More info → Run anyway**.
- The app is installed as `anotes`; launch it from the Start menu.

---

## 6. Screens (projector + browser display)

### Wired / HDMI projector

1. Connect the projector and set Windows to **Extend** these displays
   (`Win + P → Extend`).
2. In the app open **Config → Screens**. Every detected screen is listed with a
   switch, including the laptop's built-in display, and **all are off by
   default**.
3. Switch on the screen that should show verses. A borderless, always-on-top
   window opens full screen on exactly that monitor. Switch it off (or press
   **Close**) to hide it again.

Verses are sent to every switched-on screen, so you can also run the built-in
screen as a confidence monitor for the operator.

### Phone / tablet / TV over the network

The app runs a small web server on port **8722** so other devices on the same
network can act as displays.

1. When Windows Firewall asks, allow access on **Private networks**.
2. In the app open **Config → Screens → Browser display**.
3. Open the shown URL (e.g. `http://192.168.1.42:8722`) on any device on the
   same network.

Browser displays render the same page as the projector windows, so they always
match.

If the URL is not reachable, check the PC's IPv4 address for the church LAN:

```powershell
ipconfig
```

Some guest Wi‑Fi networks isolate clients; use the normal church network.

---

## Troubleshooting

| Symptom | Fix |
|---|---|
| `link.exe not found` / `msvc` errors | Install VS Build Tools with **Desktop development with C++**, then `rustup default stable-x86_64-pc-windows-msvc` |
| `bun` is not recognised | Close and reopen PowerShell, or reinstall Bun |
| `cargo` / `rustc` not found | Restart the terminal after `rustup`; check `%USERPROFILE%\.cargo\bin` is on PATH |
| Blank window after install | Install/repair the **WebView2 Evergreen Runtime** |
| MSI build fails around `light.exe` / `candle.exe` | First build needs internet (WiX is downloaded automatically). Behind a proxy, set `HTTP_PROXY`/`HTTPS_PROXY` |
| “A newer version is already installed” | Uninstall the old `anotes` from **Settings → Apps** first |
| Path too long / strange file errors | Clone to a short path like `C:\src\anotes`, and run `git config --system core.longpaths true` |
| Port 8722 already in use | The app automatically tries 8723–8731; Config shows the real port |
| Projector window stays black | Open **Config → Screens** and switch that monitor on — all screens start off |
| Projector window opens on the wrong screen | Check `Win + P` is set to **Extend**, then toggle the switch again |
| SmartScreen warning | Expected for an unsigned installer; see signing below |

---

## Optional: code signing

The MSI is unsigned by default, which is why SmartScreen warns. If you have a
code-signing certificate, configure it in `src-tauri/tauri.conf.json` under
`bundle.windows` (e.g. `certificateThumbprint`, `digestAlgorithm`,
`timestampUrl`) and rebuild. Without a certificate, leave it unsigned.

---

## Notes about what is (and is not) in the installer

**Included in the MSI:**

- The application — SvelteKit frontend + Rust binary.
- `resources\bibles.sqlite` — the Bible database, installed automatically on
  first launch (step 3).

**Created on the target machine, not in the MSI:**

- `%APPDATA%\com.amaniadam.anotes\bibles.sqlite` (copied from the bundled
  resource on first launch)
- `settings.json`, `templates.json`, `history.json` — operator preferences
- `assets\` — images/videos added in the template designer

**Not part of the clone:**

- The `tr\` folder (XML Bible sources) is optional and not needed to run.
- `node_modules`, `build`, `.svelte-kit` and `src-tauri\target` are generated by
  the steps above.

<details>
<summary>For maintainers: how a new bundled database is produced</summary>

```bash
# after importing into the working database
sqlite3 "$HOME/Library/Application Support/com.amaniadam.anotes/bibles.sqlite" \
  "VACUUM INTO 'src-tauri/resources/bibles.sqlite';"
```

Then rebuild. `src-tauri/tauri.conf.json` already lists
`resources/bibles.sqlite` under `bundle.resources`, so it is picked up
automatically. The file must exist on the build machine — a clone without it
builds an MSI with no Bible text. Since it is ~73 MB, commit it (or track it
with Git LFS) if you distribute the app by cloning.

</details>
