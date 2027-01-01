<p align="center"><img src="docs/images/banner.svg" width="100%" alt="Rusty Habitat: Explore PC activity as an animated desktop city"></p>
<h1 align="center"><img src="docs/images/icon.svg" width="40" height="40" align="middle" alt=""> Rusty Habitat</h1>
<p align="center">
  <a href="https://github.com/rusty-win-tools/Habitat/actions/workflows/windows.yml"><img src="https://github.com/rusty-win-tools/Habitat/actions/workflows/windows.yml/badge.svg?branch=main" alt="Windows CI and release"></a>
  <a href="https://github.com/rusty-win-tools/Habitat/actions/workflows/security.yml"><img src="https://github.com/rusty-win-tools/Habitat/actions/workflows/security.yml/badge.svg?branch=main" alt="Repository security"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
</p>
<p align="center"><a href="#windows-downloads">Install</a> &middot; <a href="#explore-the-island">Explore the island</a> &middot; <a href="#resources-and-privacy">Privacy</a> &middot; <a href="#build-and-test">Build</a> &middot; <a href="https://github.com/rusty-win-tools/Habitat/blob/main/docs/images/icon.ico?raw=true">Windows icon</a></p>

An animated isometric port built from your PC’s activity. Open an app and a crane builds its tower. Start a download and watch the roads and shipping lanes fill up. The city is drawn in Rust from geometry, not a video, web page or prerecorded workload.

## Windows downloads

Choose the download that matches **Settings > System > About > System type**. No GitHub account is required.

| Your PC | Installer | Portable |
| --- | --- | --- |
| Intel or AMD (x64) | [Install x64](https://github.com/rusty-win-tools/Habitat/releases/latest/download/Habitat-windows-x64.msi) | [x64 ZIP](https://github.com/rusty-win-tools/Habitat/releases/latest/download/Habitat-windows-x64.zip) |
| Windows on Arm (ARM64) | [Install ARM64](https://github.com/rusty-win-tools/Habitat/releases/latest/download/Habitat-windows-arm64.msi) | [ARM64 ZIP](https://github.com/rusty-win-tools/Habitat/releases/latest/download/Habitat-windows-arm64.zip) |

- **Installer:** Close the app before updating. Run the MSI, then open **Rusty Habitat** from Start. It installs for your account only. Uninstall in **Settings > Apps** without removing your data or portable copies.
- **Portable:** Extract the **entire ZIP** into a new folder and run `Habitat.exe`. Keep `rusty-habitat-engine.exe`, the runtime, resources and subfolders together.

Both formats contain the WinUI 3 app, its local Rust engine, .NET and the Windows App SDK.
`Habitat.exe` alone is not a portable copy. To check the download in PowerShell, run
`Get-FileHash .\Habitat-windows-x64.msi -Algorithm SHA256`, replacing the filename with your MSI or ZIP.
Compare the hash with the entry in [SHA256SUMS.txt](https://github.com/rusty-win-tools/Habitat/releases/latest/download/SHA256SUMS.txt) from the same release.

The city opens in a regular window. The first sample finds the buildings; rates need another reading. A dash means a reading is warming up or unavailable.

## Explore the island

Hover a tower or its glowing diamond to see the app, CPU share and working set. Click to pin the details, including window and process counts. Click the same tower or open water to unpin. **Buildings** lets you search or locate a tower hidden by the skyline. There are 20 app sites per district; extra apps get additional districts.

| Signal | What changes |
| --- | --- |
| Windowed apps | One tower per executable name. Existing apps start built; newly detected apps get a five-second construction sequence. Closing the last window frees the site. Memory influences height, alongside the site and architecture. |
| CPU | System load lights more rooms. An active app also brightens its own tower. |
| Network | Combined send and receive rates drive traffic on the roads. Received bytes bring cargo ships into port. |
| Disk | Physical disk reads and writes set freight train speed. Trains park at idle. |
| Battery | A full charge gives daylight, low charge brings night. With no charge reading the sky stays at sunset. Choose a fixed sky in **Settings**. |

The **City key** shows the underlying readings. Traffic is smoothed and scaled logarithmically, not one vehicle per transfer. Shops, gardens, the clock, the wheel, clouds and other scenery are decorative.

| Control | Action |
| --- | --- |
| Wheel / drag / `Home` | Zoom at the pointer / pan / fit the island |
| `+` or `−` | Zoom at the center |
| `Ctrl+F` / `←` `→` | Find an app / visit neighboring towers |
| `Page Up` / `Page Down` | Change district |
| `Space` / `E` | Pause motion and sampling / toggle low power |
| `H` / `F11` | Hide controls for an edge-to-edge window / toggle full screen |
| Right-click / `Esc` | Open city actions / go back, leave full screen or clear the pin |
| `Ctrl+B` | Collapse the sidebar on the directory and control pages |

## Optional desktop wallpaper

Choose a district, then **Wallpaper → Start wallpaper…** and confirm. Habitat creates a separate view behind the icons on the **primary display**. Minimize the controller to keep just the wallpaper. Hover and click work on the desktop; the controller keeps its own camera and pin.

**To remove it:** reopen Habitat from the taskbar and choose **Wallpaper → Detach wallpaper**, or close Habitat. Attachment is never saved or started automatically. Habitat does not replace the configured Windows wallpaper, edit the registry, install a service, hide icons or change Explorer window styles.

This mode needs Windows Explorer’s undocumented desktop layers and another OpenGL context. It may be unavailable on some shell builds, remote sessions, or graphics drivers. If Explorer restarts or the display layout changes, reconnect from the controller. The regular window works independently. Desktop interaction passively samples pointer position and primary-button state over the desktop; it does not capture input or install hooks. A click on an icon can also pin a tower. App names may be visible when sharing your screen.

## Resources and privacy

- A background sampler publishes only the latest snapshot, roughly once per second or once every three seconds on low power. Normal animation targets up to 30 fps in the focused window, 12 when unfocused and 15 on the desktop. On battery, Windows energy saver or forced low power, targets drop to 8 and 5 fps respectively.
- Minimized, cloaked or off-monitor windows stop drawing. The wallpaper checks a grid of points for desktop visibility and sleeps when covered; small exposed areas can be missed. Sampling suspends if neither view is active. Pause and sky settings apply to both views.
- Windows supplies window/process metadata, CPU times, working sets, interface octets, the `PhysicalDisk(_Total)` performance counter and power status. Tool windows, background-only apps and hidden windows are generally excluded. Matching same-name processes in the current session are grouped, so unrelated executables with identical names can merge and shared memory can be counted more than once. Protected processes may give partial readings. Very short-lived apps can fall between samples. Virtual adapters can double-count traffic; loopback and tunnel interfaces are excluded.
- No telemetry or activity logs. Only optional app updates make network requests. Habitat does not read document contents, packet payloads or command lines. The shared shell keeps a single-instance lock and appearance preferences under `%LOCALAPPDATA%\Rusty\Habitat.WinUI`. Sky, power mode, pins and camera are session-only.

## App updates

**App updates > Check for updates** compares this copy with the latest stable release on GitHub.
Turn on **Check automatically** for daily checks while the app is open and an in-app notice for each new version.
Checks are optional and off by default. They request only this app's public release address, never upload
your files or install anything. Check preferences and results are saved locally.

## Worksets and offline guide

Open **Worksets** from the sidebar or press **Ctrl+Alt+J**. Search page names,
saved worksets and the built-in guide. Press Enter to open the first matching page.
Choose **Build**, add pages in the order you use them, rearrange the steps and
save a named workset. Reopen it under **Saved** and choose a step to go there.
Press **Ctrl+Alt+J** again to pick up at the next step. A step changes the view;
it never automatically runs a command. Up to 24 worksets are stored locally in
`worksets.txt` alongside appearance settings.

## WinUI 3 and local builds

The Windows downloads use WinUI 3 and a local Rust engine. Settings and
Worksets live in `%LOCALAPPDATA%\Rusty\Habitat.WinUI`, separate from the classic app.

For a framework-dependent build, use the .NET 10 SDK, Windows App Runtime 2, stable Rust
for MSVC, Visual C++ tools and the Windows SDK:

```powershell
dotnet build .\winui\RustyHabitat.csproj -c Release -r win-x64 -p:Platform=x64
cargo test --locked --release --manifest-path .\winui\engine\Cargo.toml
```

Open `Habitat.exe` in the build output. Keep `rusty-habitat-engine.exe` and
the other output files beside it. Press **Ctrl+Alt+J** for Worksets and help.

For a self-contained build, run `.\release.ps1` from the repository root.
It checks the Rust engine, publishes the WinUI project and verifies the ZIP
under `dist`. The root Cargo project also contains the classic interface.
GitHub Actions builds x64 and ARM64, checks the installers against the ZIPs,
and publishes both formats and checksums only for the PR merge at the tip of `main`.

## Build and test

Use current stable Rust with the Windows MSVC toolchain, Visual Studio C++ build tools and the Windows SDK (including its resource compiler). Rendering uses the vendored `pulse_ui` shell with eframe/egui and OpenGL. `windows-sys` supplies the native APIs. The first build requires the Cargo dependencies.

```powershell
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
.\release.ps1
```

The release script creates the self-contained WinUI ZIP in `dist`. Tests check live process counters, counter resets, district changes, motion and construction, projected hit targets, pinned inspection, and rasterized city frames. They do **not** attach a wallpaper or change desktop settings.

### Build the Windows installer

From the repository root in PowerShell 7.3 or later, with the .NET 10 SDK:

```powershell
.\release.ps1 -Architecture x64
.\installer\build.ps1 -Architecture x64
```

Use `arm64` in both commands for Windows on Arm. The installer script restores WiX 5.0.2
in a temporary folder and checks every installed file against the ZIP before writing
the MSI to `dist`.
