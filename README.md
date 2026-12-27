# SMPM

**Speed Monitor Pro Max** shows your live download and upload speed on the Windows taskbar, next to the clock.

```
↑ 57.2 KB/s
↓ 12.1 MB/s
```

One small `.exe` for 64-bit Windows 10 and 11. No installer and no admin rights.

It shows the traffic passing through your connection right now, as Task Manager does. It is not a speed test, sends nothing over the network, and reads 0 when nothing is downloading.

## Use

Download `smpm.exe` from [Releases](https://github.com/ssrion/SMPM/releases) and run it. The speeds appear beside the tray icons.

- **Move it:** drag it along the taskbar. If it ends up somewhere awkward, run the `.exe` again to bring it back.
- **Settings:** right-click it.

| Setting | Choices |
| --- | --- |
| Units | Bytes (KB/s, MB/s) or bits (Kbps, Mbps) |
| Update every | 1, 2 or 5 seconds |
| Network adapter | Automatic (whichever one carries your internet) or a specific one |
| Start with Windows | On or off |

Settings are saved in `%APPDATA%\SpeedMonitorProMax\settings.ini`.

To remove the app, turn off **Start with Windows**, choose **Exit**, then delete the `.exe` and that folder.

## Build

1. Install [Rust](https://rustup.rs) 1.88 or newer. On Windows it also asks for the Visual Studio C++ Build Tools; accept the default options, which include the Windows SDK.
2. In this folder, run:

```
cargo build --release
```

The app is then at `target\release\smpm.exe`. Run the tests with `cargo test`.

## Releases

GitHub Actions builds and tests every push, including a check that the speeds really appear in a Windows taskbar. The `.exe` is attached to each run. To publish a version, push a tag:

```
git tag v0.1.0
git push origin v0.1.0
```

## Good to know

- It appears on the main taskbar only, not on second monitors.
- Windows does not reserve space for it. If taskbar buttons or the Widgets button overlap it, drag it to a free spot.
- Traffic on your local network, such as copying to a NAS, counts too.
- Windows has no official way to add text to the taskbar. The app places its own window inside Explorer's taskbar, so a future Windows update could break it.

## Code

| File | What it does |
| --- | --- |
| `src/main.rs` | Start-up, timer, right-click menu, dragging |
| `src/widget.rs` | The window inside the taskbar and its drawing |
| `src/layout.rs` | Works out where the widget goes |
| `src/net.rs` | Reads the adapter counters and turns them into a speed |
| `src/format.rs` | Speed to text |
| `src/config.rs` | Settings file |
| `src/registry.rs` | Light or dark taskbar, and Start with Windows |
| `ci/smoke-test.ps1` | The taskbar check that GitHub Actions runs |
