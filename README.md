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
| AMD driver | ULPS (`EnableUlps` + `EnableUlps_NA`, blocked on RDNA4: RX 9000 series and Radeon AI PRO R9700, matched by PCI device id), shader cache (binary and string formats), DX9/DX11 Navi UMD switch with adapter restart, legacy RadeonSettings.exe fix | MPO-GPU-FIX `ULPS`, `SHADERCACHE`, `DXHandler`, `RadeonConflictHelper` |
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
  them, and also never parsed the two-word `GDIDPISCALING DPIUNAWARE`. A second flag of an option
  the UI shows as one choice (such as `WIN8RTM` after `WIN7RTM`) is kept too, until you pick a
  value for that option.
- Writing a power setting re-applies only the active plan. The original made the edited plan active.
- A power setting that can't be read is left out with a note on the Power page, instead of failing
  the whole page.
- When TuneKit runs as a different account than the one signed in (another administrator's password
  typed into the UAC prompt), per-user settings change that other account. The sidebar, the per-user
  graphics fixes and the compatibility page then say so. In demo mode,
  `TUNEKIT_MOCK_OTHER_ACCOUNT=1` previews this.
- Display modes are looked up by `modeInfoIdx`, not by `id`.
- Settings that need a restart are collected in a "Restart required" banner, and restarting asks for
  confirmation.
- Turning a graphics fix off restores the value it replaced. TuneKit saves that value under
  `Software\TuneKit\Restore` (in HKLM or HKCU, matching the fix) when the fix is first turned on, and
  removes the key again afterwards. Writing a fixed "off" value instead (such as `HwSchMode=2`)
  would turn HAGS on for systems where it had been off by default. If another program changes the
  value while the fix is on, turning the fix off still restores the value TuneKit saved.
- Opening a page never writes anything. Stored values outside the range a device or power setting
  reports (for example a `MessageNumberLimit` above the device's maximum) are shown as they are, not
  clamped and saved.
- Removing a process priority or compatibility entry also removes the key it leaves empty, and
  clearing the small processor mask removes the empty `KGroups` keys.
- A program added on the Compatibility page is saved once an option is turned on. Turning every
  option off removes its value, instead of leaving a lone `~`.
- A `TdrLevel` that isn't one of the listed choices is shown as "Custom (n)", and any choice,
  "Windows default" included, replaces it.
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
  "purge standby list". Which action the original's hotkey triggers wasn't recovered. A letter,
  digit or editing key needs Ctrl or Alt; only F1–F24 can be bound alone, because a global hotkey
  takes its key away from every other program.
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

`cargo test` runs the core tests: GPU classification, NVIDIA version numbers, DX profile rewriting,
shader-cache encoding, compat parsing, export formats, memory math, and which fixes the running
Windows and GPU driver support.

## Verification status

Last updated 2026-11-30.

**Build checks**

- The code compiles with no warnings, and clippy is clean for both `x86_64-pc-windows-gnu` and
  the host target. All unit tests pass: 47 on Windows, 45 elsewhere (two tests cover
  Windows-only code). CI runs the tests and clippy on pushes to main and on pull requests.
- The release `.exe` was launched under Wine (Vulkan/lavapipe) and visited every page
  (`TUNEKIT_SHOTS`). No crashes. Display paths were read live. APIs that Wine doesn't implement
  (powrprof, memory-list info, multi-plane overlay caps) show inline errors instead of failing.

**Real hardware: Windows 11 25H2 (build 26200), NVIDIA RTX 4070 desktop**

Only reading was tested here. No setting was changed on this machine.

- Launched elevated and opened every page in screenshot mode. No crashes.
- Adapter detection found the RTX 4070 and Microsoft Basic Render. The driver version is shown
  as NVIDIA's release number (`32.0.15.9174` → 591.74).
- The GPU-scheduling check got an answer from both adapters: the NVIDIA driver supports it (caps
  `0x9`), the software adapter doesn't. No graphics fix is greyed out.
- Start-up and shutdown were timed with `TUNEKIT_TRACE=1` (five runs each). See
  [Start-up and the GPU](#start-up-and-the-gpu).

**VMs, restored from a clean snapshot before each run; afterwards the registry matched the
baseline**

| Date | System | What was tested |
|---|---|---|
| 2026-11-29 | Windows 11 IoT Enterprise LTSC 2024 (24H2) | UAC launch. Every page. The graphics fixes on and off (with a restart). On a USB controller: MSI, message limit, priority, policy and affinity writes (with a restart). CPU scheduling masks. Process priorities. Per-user and all-users compatibility entries. Power settings. All memory commands and the hotkey. Every export, including restoring from `.reg` and `.bat`. |
| 2026-11-29 | Same VM | Windowed-games fix: on and off from no value, keeping other fields in the string, and working alongside Windows' own switch in Settings. |
| 2026-11-30 | Same VM | Greying out: every fix is available except GPU scheduling, because the VMware display driver doesn't support it. |
| 2026-11-30 | Windows 10 LTSC 2021 (21H2, build 19044) | These fixes are greyed out with their reason: overlay minimum FPS, windowed games and GPU scheduling. Clicking one writes nothing. A fix applied beforehand can still be turned off, and then greys out. The Overview shows it as "Applied, no effect". |

**Not tested yet**

- **Changing settings on real hardware.** On real hardware, only reading has been tested. No
  setting has been changed on a real machine, so the real effect of a GPU fix (on flicker,
  latency or stability) is unmeasured.
- **The AMD page** (ULPS, shader cache, DX switch). No AMD GPU has been available, real or
  virtual.
- **Intel GPUs, laptops with two GPUs, and Windows 11 21H2 (build 22000).**

Try changes on a disposable install first. If TuneKit crashes, a dialog appears and the details go
to `%LOCALAPPDATA%\TuneKit\crash.log`.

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
