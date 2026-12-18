# Development

## Building

Native on Windows (MSVC or GNU toolchain):

```
cargo build --release
```

Cross-compiling from Linux needs `mingw-w64`:

```
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

`build.rs` embeds the Windows resources: the icon (`assets/tunekit.ico`), version information
taken from `Cargo.toml`, and the manifest (`assets/tunekit.manifest`), which requests
administrator rights and per-monitor DPI awareness. On MSVC the resource compiler comes from the
Windows SDK; on GNU it's `windres` from mingw-w64.

## Code layout

```
src/core/   platform-independent logic and data model (unit tested on any OS)
src/sys/    Windows implementation: registry, SetupAPI, DisplayConfig/D3DKMT, powrprof, ntdll
src/mock/   demo backend with the same API as sys
src/ui/     egui application: shell, theme, widgets, one module per page
assets/     icon and manifest
scripts/    icon generator and release signing
```

`cargo test` runs the core tests: GPU classification, NVIDIA version numbers, DX profile rewriting,
shader-cache encoding, compatibility-flag parsing, export formats, memory math, and which fixes the
running Windows and GPU driver support.

## Demo mode

On non-Windows targets `sys` is replaced by `src/mock` (sample data, in-memory writes), so the
interface runs anywhere:

```
cargo run
```

| Variable | Effect |
|---|---|
| `TUNEKIT_SHOTS=<dir>` | Visit every page, save a PNG of each to `<dir>`, then exit. Pages the machine doesn't offer (AMD without an AMD GPU) are skipped and noted in `<dir>shots.log`, as are failed writes. Starts from default settings kept in `<dir>\settings.ron`, so it never uses or changes your own. Works headless, for example under `xvfb-run` with lavapipe. |
| `TUNEKIT_SHOTS_SIZE=min` | With `TUNEKIT_SHOTS`, open the window at this size instead of the default: `min` for the smallest size TuneKit allows (860 × 560), or `WIDTHxHEIGHT` in points. Check layout changes at `min`. |
| `TUNEKIT_MOCK_BUILD=19044` | Demo mode pretends to be that Windows build, to preview greyed-out fixes. |
| `TUNEKIT_MOCK_OTHER_ACCOUNT=1` | Demo mode pretends the UAC prompt was answered with another administrator account. |

## Diagnostics

| Variable | Effect |
|---|---|
| `TUNEKIT_TRACE=1` | Log start-up and shutdown timings to `%LOCALAPPDATA%\TuneKit\timing.log`. |
| `WGPU_BACKEND` | Force a graphics backend: `dx12`, `vulkan` or `gl`. |
| `WGPU_POWER_PREF` | `low` or `high` to pick the integrated or discrete GPU for the window. |

Crashes are written to `%LOCALAPPDATA%\TuneKit\crash.log`.

### Start-up and the GPU

On Windows the window's GPU device is created on DX12 only, with a single adapter enumeration and
the power-saving GPU preferred (`src/ui/gpu.rs`). eframe's default starts Vulkan, DX12 and OpenGL
and enumerates adapters twice, which costs about 40 ms more on an RTX 4070 desktop and loads every
installed Vulkan layer (Steam, OBS…) into the process. If DX12 fails, TuneKit falls back to
eframe's automatic selection. It also runs on Microsoft Basic Display (WARP).

## Windows version support

Each graphics fix declares what it needs (`Requires` in `src/core/tweaks.rs`). At start-up TuneKit
reads the real build number (`CurrentBuildNumber`) and asks every display adapter whether its
driver supports hardware-accelerated GPU scheduling (`D3DKMTQueryAdapterInfo`,
`KMTQAITYPE_WDDM_2_7_CAPS`). When support can't be determined, nothing is blocked.

| Fix | Needs |
|---|---|
| Remove overlay minimum FPS | Windows 11 (build 22000) |
| Disable optimizations for windowed games | Windows 11 22H2 (build 22621) |
| Disable hardware-accelerated GPU scheduling | Windows 10 2004 (build 19041) and a GPU driver that supports it |
| Disable MPO, disable hardware overlays, TDR delay, fullscreen direct flip | Any supported Windows 10 or 11 |

The overlay rows come from which system files contain each value name: `OverlayMinFPS` is in
`dwmcore.dll` on Windows 11 22621, 26100 and 26200 but in no graphics binary on Windows 10 19041
or 19044. `DisableOverlays` (`dxgkrnl.sys`) and `OverlayTestMode` (`dwmcore.dll`, `win32k`) are on
all of them.

## Implementation notes

- Adapters and PCI properties come from SetupAPI/cfgmgr32; TuneKit doesn't use WMI.
- AMD settings touch only AMD display-class profiles (matched by `MatchingDeviceId` and
  `ProviderName`), and the DX switch restarts only the AMD adapters whose profile changed.
- Compatibility flags the interface doesn't model are kept when an entry is edited.
- Writing a power setting re-applies the active plan without changing which plan is active. A power
  setting that can't be read is left out with a note instead of failing the page.
- Display modes are looked up by `modeInfoIdx`.
- Stored values outside the range a device or power setting reports are shown as they are, not
  clamped and saved.
- Removing a process priority or compatibility entry also removes the key it leaves empty.
- Exports read fresh registry values. A read or encoding error cancels the save.
  Restore files only remove managed values. Registry imports skip keys absent at capture time.
  Batch restores also remove managed values created later under those keys.
  Batch restores use Windows PowerShell and the 64-bit registry view. Only hex-encoded
  data follows the script. Failed operations produce a nonzero exit code.
- Memory lists are purged with `NtSetSystemInformation(SystemMemoryListInformation)`. The global
  hotkey uses `RegisterHotKey`; a letter, digit or editing key needs Ctrl or Alt, and only F1–F24
  can be bound alone.

## Icon

`assets/tunekit.ico` and `assets/tunekit.png` are generated. To change the design, edit
`scripts/make-icon.ps1` and run it on Windows:

```
pwsh scripts/make-icon.ps1
```
