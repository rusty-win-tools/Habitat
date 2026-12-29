![Rusty Habitat](docs/images/banner.svg)

# Rusty Habitat

An animated isometric port built from your PC’s activity. Open an app and a crane builds its tower. Start a download and watch the roads and shipping lanes fill up. The city is drawn in Rust from geometry, not a video, web page or prerecorded workload.

**[Download the latest release](https://github.com/rusty-win-tools/Habitat/releases/latest)** · Windows 10/11 · x64 and ARM64

Extract the archive and run `Habitat.exe` as your usual Windows user. The city opens in a regular window. The first sample finds the buildings; rates need another reading. A dash means a reading is warming up or unavailable.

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
- No telemetry, network requests or activity logs. Habitat does not read document contents, packet payloads or command lines. The shared shell keeps a single-instance lock and appearance preferences under `%LOCALAPPDATA%\Habitat`. Sky, power mode, pins and camera are session-only.

## Build and test

Use current stable Rust with the Windows MSVC toolchain, Visual Studio C++ build tools and the Windows SDK (including its resource compiler). Rendering uses the vendored `pulse_ui` shell with eframe/egui and OpenGL. `windows-sys` supplies the native APIs. The first build requires the Cargo dependencies.

```powershell
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
.\release.ps1
```

The release script creates the native executable and archive in `dist`. Tests check live process counters, counter resets, district changes, motion and construction, projected hit targets, pinned inspection, and rasterized city frames. They do **not** attach a wallpaper or change desktop settings.
