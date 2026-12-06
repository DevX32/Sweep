<p align="center"><img src="assets/logo.svg" width="128" alt="Sweep logo"></p>

# Sweep

[![CI](https://github.com/DevX32/sweep/actions/workflows/ci.yml/badge.svg)](https://github.com/DevX32/sweep/actions/workflows/ci.yml)

## Features

- **Programs**: installed apps, filter, uninstall, open install location, export CSV, leftover scan (Safe/Moderate/Advanced) with registry backup before delete.
- **Windows Apps**: removable Appx packages.
- **Startup**: Run/RunOnce keys and user/common Startup folder entries.
- **Browsers**: Chrome/Edge/Brave/Firefox extension folders across all profiles; clear browser caches.
- **Network**: TCP/UDP connections and listening ports (netstat) with owning process, filter, listening-only toggle, end selected process; auto-refreshes every 2s.
- **Services**: all Windows services (running and stopped) with start/stop selected service; auto-refreshes every 5s.
- **Processes**: running processes sorted by memory, end selected process; auto-refreshes every 2s.
- **Junk Cleaner / Evidence**: temp scan/delete, Recycle Bin, Recent, DNS flush, clipboard clear.
- **History / Backups**: action log, registry backups, restore latest backup.
- **Windows Tools**: Services, Task Scheduler, msconfig, Regedit, Disk Cleanup, and more.

## Code layout

- `src/main.rs` entry point
- `src/models.rs` shared types and app state
- `src/app.rs` actions
- `src/scanner.rs` leftover and junk scanning
- `src/registry.rs` installed apps, startups, browser extensions, registry delete/backup
- `src/components.rs` sidebar, header, actions, logo, panels
- `src/ui.rs` main layout and pages
- `src/log.rs` logs and backup listing
- `src/native.rs` Win32 borderless-window helpers

## Build

Requires Rust (MSVC), Visual Studio C++ tools, and Windows SDK desktop libs.

```powershell
cd C:\Users\DevX\Documents\Projects\Sweep
cargo run
```

Release builds use LTO, one codegen unit, and stripping (`Cargo.toml` `[profile.release]`).
