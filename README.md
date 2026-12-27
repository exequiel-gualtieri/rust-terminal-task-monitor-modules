# Task Monitor modules

Modules for [Rust Terminal Task Monitor](https://github.com/exequiel-gualtieri/rust-terminal-task-monitor). They are not the program itself: install them from its Settings (`S`), in *Available modules*.

| Module | What it adds |
|---|---|
| `disk` | What the disks read and write |
| `network` | Data received and sent |
| `icons` | Icons for the panel and well-known programs, with Microsoft's Cascadia Mono NF font. It installs nothing |

They work on 64-bit Windows 10 and 11, without administrator rights, telemetry or network access. Disk and network only read counters.

Icons loads its font only while it is on, and only the window of the panel uses it. When you turn it off or close the panel, the window gets its font back and nothing is left. Meanwhile, other programs may see the font in their lists. Windows Terminal only accepts installed fonts, so there the module offers to open the panel in a classic console window.

## Writing one
A module is a program that prints lines of text, and taskmon does not need to know it. See [how to write a module](https://github.com/exequiel-gualtieri/rust-terminal-task-monitor/blob/main/docs/modules.md).

## Versions and signatures
Each module has its own version. `catalog/v2/` has one signed card per module, and taskmon 0.8.0 or later lists whatever is there. `catalog/*.txt` are the cards of the first versions, for taskmon 0.5 to 0.7: they must not change.

To publish, add the texts to `modules.json` and run `pwsh -File tools/publish-module.ps1 -Id icons -Version 1.0.0` on the Windows profile that keeps the signing key. It tests, builds, publishes the file, checks it and signs its card. The key cannot be exported: losing it means a new version of taskmon with another one.

## License
Copyright © 2026 Exequiel Gualtieri. [AGPL-3.0-only](LICENSE), with the additional terms in [NOTICE](NOTICE). The font in `fonts/` belongs to Microsoft and keeps its own [SIL Open Font License](fonts/LICENSE-Cascadia.txt).
