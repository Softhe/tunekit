<p align="center">
  <img src="assets/tunekit.png" width="96" alt="TuneKit icon">
</p>

<h1 align="center">TuneKit</h1>

<p align="center">
  GPU, interrupt, power and memory tuning for Windows, in one small native app.
</p>

---

TuneKit puts the Windows settings that affect graphics stability, latency and responsiveness on
one screen. Most of them live in the registry, in hidden power settings or behind undocumented
APIs. TuneKit shows what each one is set to now, lets you change it, and lets you put it back.

It's a single `.exe` of about 12 MB. It needs no installer, no .NET, no Python and no WebView2,
and it runs on Windows 10 and 11 (x64). It asks for administrator rights at start-up, because
almost everything it changes is system-wide.

## What it does

| Page | What you can do |
|---|---|
| **Overview** | See every display adapter (vendor, integrated or discrete, driver version), which fixes are applied, and a link to the right driver download (NVCleanstall for NVIDIA). |
| **Graphics fixes** | Turn off multiplane overlays (MPO) and hardware overlays, remove the overlay minimum FPS, turn off hardware-accelerated GPU scheduling, raise the TDR delay or change TDR level, force fullscreen direct flip, and turn off optimizations for windowed games. |
| **AMD driver** | Turn ULPS on or off, change the shader cache mode, switch the DX9/DX11 driver path on Navi cards (restarting only the affected adapter), and repair a broken legacy Radeon Settings install. |
| **Interrupts** | Per PCI device: MSI on or off, message limit, interrupt priority, policy and CPU affinity. Filter to HD Audio devices. |
| **Displays** | Active display paths with resolution, refresh rate, timings, pixel format and overlay plane support. |
| **Power plans** | Every plan and every setting, including the hidden ones, with AC and battery values. Activate a plan or export it as `.pow`. |
| **CPU scheduling** | Edit `ReservedCpuSets` and the small processor mask. |
| **Process priorities** | Set CPU, I/O and memory priority for any program by executable name. |
| **Compatibility** | Edit compatibility layers per program (DPI scaling, Windows version, fullscreen optimizations and so on), for the current user or all users. |
| **Memory** | Live memory list sizes. Purge the standby list, low-priority standby list, modified list or all working sets, from a button or a global hotkey. |

The [wiki](https://github.com/Softhe/tunekit/wiki) explains every page and setting. The `?` buttons in
the app open the matching section.

Interrupts, CPU scheduling, process priorities and compatibility can each be exported as a
`.reg` file or a `.bat` script that writes the exported settings back. Running a process priorities
or compatibility export doesn't remove programs added after the export. The wiki page for each
section says what its export undoes. Restores preserve unrelated registry values. For Interrupts and CPU scheduling,
registry files skip keys missing at export time to avoid creating empty keys. Use the batch
script to undo settings added under those missing keys later. Batch restores require Windows PowerShell and report failures in the console.
Run machine-wide restores as administrator. Current-user settings apply to the account running
the restore.

## Safe by design

- **Opening a page never writes anything.** Values are only written when you change them.
- **Turning a fix off restores what was there before.** When a graphics fix is first turned on,
  TuneKit saves the value it replaces and puts it back when you turn the fix off, instead of
  writing a fixed "off" value that may not match your system's default.
- **Fixes your system can't use are greyed out** with the reason, for example a fix that needs
  Windows 11 22H2, or GPU scheduling on a driver that doesn't support it. A fix that's already
  applied stays switchable so you can remove it.
- **Restarts are collected, not forced.** Changes that need a restart are listed in a banner, and
  restarting asks first.
- **No downloads, no telemetry, no background service.** TuneKit talks to Windows directly and
  nothing else. It does not run at start-up and leaves nothing running when closed (the memory
  hotkey works while the window is open).
- **It tells you when it's changing someone else's settings.** If the UAC prompt was answered with
  a different administrator account, per-user settings belong to that account, and TuneKit says so.

## Download

Get `tunekit.exe` from the [Releases](https://github.com/Softhe/tunekit/releases) page and run it.
There's nothing to install. TuneKit keeps its preferences (such as the hotkey) in
`%APPDATA%\TuneKit`, and the values it needs to undo a graphics fix under `Software\TuneKit\Restore`
in the registry until the fix is turned off.

Releases are built by GitHub Actions from a signed tag. Each release lists the SHA-256 of the
`.exe` and says whether it is code-signed. Until it is, or until a newly signed release has built
up a reputation, Windows SmartScreen may show "Windows protected your PC" (choose **More info →
Run anyway**). To check that a download really came from this repository's release workflow:

```
gh attestation verify tunekit.exe --repo Softhe/tunekit
```

## Before you change anything

These settings work at the driver and kernel level. A wrong interrupt affinity or a reserved CPU
set can make a system slow or unstable until you undo it. Some suggestions:

- Change one thing at a time and see whether it helps.
- Export the current state first (the export buttons on each page), or create a restore point.
- If a fix doesn't help, turn it off again. TuneKit restores the original value.

TuneKit has been tested on Windows 11 24H2 and 25H2 and Windows 10 LTSC 2021, in virtual
machines and on an NVIDIA desktop. The AMD page has not yet been tested on AMD hardware. Reports
from other systems are welcome.

If TuneKit crashes, a dialog appears and the details are saved to
`%LOCALAPPDATA%\TuneKit\crash.log`. Please attach that file to an issue.

## Building from source

You need [Rust](https://rustup.rs) 1.95 or later.

```
cargo build --release
```

The result is `target\release\tunekit.exe`. On Linux or macOS, `cargo run` starts the interface
in demo mode with sample data, which is handy for UI work. See
[docs/development.md](docs/development.md) for cross-compiling, demo mode, screenshots, tests and
diagnostics, and [docs/releasing.md](docs/releasing.md) for signing a release.

## Contributing

Bug reports and pull requests are welcome. Please run `cargo fmt`, `cargo clippy --all-targets`
and `cargo test` before opening a pull request; CI checks all three on Windows and Linux.

## Acknowledgements

The [MPO-GPU-FIX](https://github.com/RedDot-3ND7355/MPO-GPU-FIX) project by RedDot-3ND7355 also documents
several of the graphics and AMD fixes.

## License

[MIT](LICENSE)
