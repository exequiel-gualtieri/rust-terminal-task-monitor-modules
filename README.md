# Task Monitor modules

Independent optional collectors for [Rust Terminal Task Monitor](https://github.com/exequiel-gualtieri/rust-terminal-task-monitor). These are not the application download. Install them from its Settings drawer.

Windows 10/11 x64 target; read-only, no elevation, no telemetry or network access in either collector. Disk reads physical disk byte rates using PDH; Network reads interface byte counters with GetIfTable2. Both emit versioned bounded stdout messages.

## Protocol 1
First line: `TASKMON/1 disk` or `TASKMON/1 network`. Subsequent lines: `disk READ_BPS WRITE_BPS` or `network RX_BPS TX_BPS`; use `unavailable` if counters are unavailable. One sample per second. Integers are unsigned 64-bit. No stdin or extra output. The host starts collectors only when active and terminates its own children when disabled.

## Versioning
Module versions are independent of Task Monitor releases. Protocol 1 must remain backward compatible; incompatible changes require a new protocol number. The official catalog identifies assets and integrity hashes; the monitor must verify compatibility and signatures before execution. No automatic downloads on startup.

## Publishing a compatible module update
On the original signing Windows user profile, run `pwsh -File tools/publish-module.ps1 -Kind disk -Version 1.0.1` (or network). The script tests and builds the selected collector, publishes its release, downloads the exact asset to verify it, and signs the catalog with the non-exportable user key. Never commit the private key. The public key is embedded in the host; loss of that Windows signing key requires a new trusted host release. A protocol-breaking module must not replace this protocol-1 catalog. The user can uninstall/re-download to obtain a newer signed version; nothing updates automatically.
