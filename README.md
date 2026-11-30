# TuneKit

One native Windows tool that combines and rewrites, from scratch in Rust:

- **MPO-GPU-FIX** (C#/.NET 10, WinForms): GPU/compositor registry fixes and AMD driver tools
- **Windows MultiTool** (Python + React/WebView2): PCI interrupts, displays, IFEO priorities,
  CPU scheduling masks, power settings, compatibility layers
- **Game Mode.exe** (protected .NET binary, reverse engineered): memory-list purging + hotkey

It's a single elevated `.exe` (~13 MB). It needs no .NET, Python or WebView2 runtime and no WMI.
The interface is new: one sidebar app built with egui/wgpu. It also runs on Microsoft Basic
Display (WARP).

## Pages and where each feature came from

| Page | Features | Origin |
|---|---|---|
| Overview | Adapter detection (SetupAPI/cfgmgr32), vendor/iGPU/virtual classification, primary GPU, driver download link, fix status | MPO-GPU-FIX `GPUDetection` |
| Graphics fixes | MPO (`OverlayTestMode=5`), `OverlayMinFPS=0`, `DisableOverlays=1`, HAGS (`HwSchMode`), `TdrDelay=10`, `TdrLevel`, force direct flip (`GameDVR_FSEBehaviorMode=2`), disable optimizations for windowed games (`SwapEffectUpgradeEnable=0` in `DirectXUserGlobalSettings`, new) | MPO-GPU-FIX `UIHandles` |
| AMD driver | ULPS (`EnableUlps` + `EnableUlps_NA`, blocked on RX 9000), shader cache (binary and string formats), DX9/DX11 Navi UMD switch with adapter restart, legacy RadeonSettings.exe fix | MPO-GPU-FIX `ULPS`, `SHADERCACHE`, `DXHandler`, `RadeonConflictHelper` |
| Interrupts | MSI on/off, message limit, device priority, policy, affinity mask, HD Audio filter (replaces the HDAUDBUS window), `.reg`/`.bat` export | Windows MultiTool `PCI_IRQs`; MPO-GPU-FIX `bsodfix` |
| Displays | Active paths, timings, pixel format, MPO plane caps | Windows MultiTool `DISPLAY_INFO` |
| Power plans | All schemes, every setting including hidden ones, AC/DC values, activate, `.pow` export | Windows MultiTool `POWER_SETTINGS` |
| CPU scheduling | `ReservedCpuSets`, `SmallProcessorMask`, export | Windows MultiTool `SCHEDULING` |
| Process priorities | IFEO `PerfOptions` CPU/IO/page priority, export | Windows MultiTool `IFEO` |
| Compatibility | `AppCompatFlags\Layers` per program (HKCU/HKLM), export | Windows MultiTool `COMPATIBILITY_OPTIONS` |
| Memory | Page-list stats; purge standby / low-priority standby / modified / working sets; global hotkey | Game Mode (see below) |

### Behaviour changes from the originals

- No WMI: adapters and PCI properties come from SetupAPI/cfgmgr32, so the "repair WMI" flow is gone.
- AMD settings touch only AMD class profiles (matched by `MatchingDeviceId`/`ProviderName`), not every
  display profile.
- The DX switch restarts only the AMD adapters whose profile changed. The original restarted the
  "primary" adapter, which can be the NVIDIA dGPU on a hybrid laptop.
- The legacy RadeonSettings.exe rename is now an explicit, confirmed action. The original did it
  silently at startup.
- Compatibility flags the UI doesn't model are kept when you edit an entry. The original dropped
  them, and also never parsed the two-word `GDIDPISCALING DPIUNAWARE`.
- Writing a power setting re-applies only the active plan. The original made the edited plan active.
- Display modes are looked up by `modeInfoIdx`, not by `id`.
- Settings that need a restart are collected in a "Restart required" banner, and restarting asks for
  confirmation.
- Turning a graphics fix off restores the value it replaced. TuneKit saves that value under
  `Software\TuneKit\Restore` (in HKLM or HKCU, matching the fix) when the fix is first turned on, and
  removes the key again afterwards. Writing a fixed "off" value instead (such as `HwSchMode=2`)
  would turn HAGS on for systems where it had been off by default.
- Opening a page never writes anything. Stored values outside the range a device or power setting
  reports (for example a `MessageNumberLimit` above the device's maximum) are shown as they are, not
  clamped and saved.
- Removing a process priority or compatibility entry also removes the key it leaves empty, and
  clearing the small processor mask removes the empty `KGroups` keys.
- Interrupt and CPU scheduling exports restore the exported state exactly. A key that didn't exist
  at export time is deleted on import (`[-key]` in `.reg`), instead of being recreated empty, and
  the `.bat` deletes a value only if it exists, so a restore prints no errors.

### Game Mode: what was reproduced and what wasn't

The reverse-engineering evidence (`gamemode/REVERSE_ENGINEERING_REPORT.md`, `FUNCTIONAL-REPRODUCTION.md`)
supports only these behaviours:

- **Reproduced:** at startup, Game Mode downloads `EmptyStandbyList.exe` from Dropbox. TuneKit
  instead runs the same memory-list commands natively (`NtSetSystemInformation`,
  `SystemMemoryListInformation`). It downloads and runs nothing.
- **Reproduced (inferred binding):** the binary has key-binding UI strings (`Key {0}`, `Press`,
  `None`) and global keyboard hooks. TuneKit offers a global hotkey (`RegisterHotKey`) bound to
  "purge standby list". Which action the original's hotkey triggers wasn't recovered.
- **Not reproduced:** the cross-process memory read/write layer and foreground-window tracking. They
  exist in the binary but no user-facing feature was tied to them. Online serial/HWID licensing is
  deliberately excluded.

## Building

Native on Windows (MSVC or GNU toolchain):

```
cargo build --release
```

Cross-compiling from Linux (needs `mingw-w64`):

```
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

The binary embeds a manifest that requests administrator rights and per-monitor DPI awareness.

## Developing the interface off Windows

On non-Windows targets `sys` is replaced by `src/mock` (sample data, in-memory writes), so the UI
runs in demo mode:

```
cargo run
# Headless screenshots of every page (PNG) — e.g. under Xvfb with lavapipe:
TUNEKIT_SHOTS=/tmp/shots xvfb-run -a cargo run
```

## Layout

```
src/core/   platform-independent logic + data model (unit tested on any OS)
src/sys/    Windows implementation: registry, SetupAPI, DisplayConfig/D3DKMT, powrprof, ntdll
src/mock/   demo backend with the same API as sys
src/ui/     egui application: shell, theme, widgets, one module per page
```

`cargo test` runs the core tests: GPU classification, DX profile rewriting, shader-cache encoding,
compat parsing, export formats and memory math.

## Verification status

- The code compiles with no warnings and clippy is clean for `x86_64-pc-windows-gnu`. The core
  logic unit tests pass.
- The release `.exe` was launched under Wine (Vulkan/lavapipe) and visited every page
  (`TUNEKIT_SHOTS`). No crashes. Display paths were read live. APIs that Wine doesn't implement
  (powrprof, memory-list info, multi-plane overlay caps) show inline errors instead of failing.
- Tested on 2026-11-29 in a Windows 11 IoT Enterprise LTSC 2024 VMware VM, from a clean snapshot
  each time: UAC launch, every page, the graphics fixes on and off (with a restart), MSI, message
  limit, priority, policy and affinity writes on a USB controller (with a restart), CPU scheduling
  masks, process priorities, per-user and all-users compatibility entries, power settings, all
  memory commands and the hotkey, and every export, including restoring from `.reg` and `.bat`.
  After each run the registry matched the baseline.
- Not yet run on real hardware, and the VM has no AMD GPU: the AMD page (ULPS, shader cache, DX
  switch) is untested, and so is the real effect of any GPU fix. Test those on a disposable
  install first.
- If it crashes, a dialog appears and details go to `%LOCALAPPDATA%\TuneKit\crash.log`.

## Older Windows versions

Each graphics fix declares what it needs (`Requires` in `src/core/tweaks.rs`). At start-up TuneKit
reads the real build number (`CurrentBuildNumber` in the registry) and asks every display adapter
whether its driver supports hardware-accelerated GPU scheduling (`D3DKMTQueryAdapterInfo`,
`KMTQAITYPE_WDDM_2_7_CAPS`). A fix the system can't use is greyed out with the reason, for example
"Needs Windows 11 22H2 or later" for the windowed-games setting on Windows 10 LTSC 2021 (21H2). One
that is already applied stays switchable so it can be removed. When support can't be determined,
nothing is blocked.

| Fix | Needs |
|---|---|
| Remove overlay minimum FPS | Windows 11 (build 22000) |
| Disable optimizations for windowed games | Windows 11 22H2 (build 22621) |
| Disable hardware-accelerated GPU scheduling | Windows 10 2004 (build 19041) and a GPU driver that supports it |
| Disable MPO, disable hardware overlays, TDR delay, fullscreen direct flip | Any supported Windows 10 or 11 |

The overlay rows come from which system files contain each value name: `OverlayMinFPS` is in
`dwmcore.dll` on Windows 11 22621, 26100 and 26200 but in no graphics binary on Windows 10 19041
or 19044. `DisableOverlays` (`dxgkrnl.sys`) and `OverlayTestMode` (`dwmcore.dll`, `win32k`) are on
all of them. Build 22000 wasn't checked.

In demo mode, `TUNEKIT_MOCK_BUILD=19044` previews this.

## Start-up and the GPU

On Windows the window's GPU device is created on DX12 only, with a single adapter enumeration
and the power-saving GPU preferred (`src/ui/gpu.rs`). eframe's default starts Vulkan, DX12 and
OpenGL and enumerates adapters twice, which costs about 40 ms more on an RTX 4070 desktop and loads
every installed Vulkan layer (Steam, OBS…) into the process. If DX12 fails, TuneKit falls back to
eframe's automatic selection. To force a backend, set `WGPU_BACKEND` (`dx12`, `vulkan`, `gl`) and
optionally `WGPU_POWER_PREF` (`low`, `high`).

Set `TUNEKIT_TRACE=1` to log start-up and shutdown timings to `%LOCALAPPDATA%\TuneKit\timing.log`.
