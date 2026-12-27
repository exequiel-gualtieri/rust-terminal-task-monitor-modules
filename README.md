# Task Monitor modules

Modules for [Rust Terminal Task Monitor](https://github.com/exequiel-gualtieri/rust-terminal-task-monitor). They are not the program itself: install them from its Settings (`S`), in *Available modules*.

| Module | What it adds |
|---|---|
| `disk` | What the disks read and write |
| `network` | Data received and sent, in MiB/s or Mbit/s |
| `npu` | Use and memory of the neural processor, in its own graph. Without an NPU it only says so |
| `numbers` | The percentage of each graph in large figures, over its corner. Needs taskmon 0.9.0 or later |
| `icons` | Icons for the panel and well-known programs, with Microsoft's Cascadia Mono NF font |

They work on 64-bit Windows 10 and 11, without administrator rights, telemetry or network access. Disk, network and NPU only read counters.

A font belongs to the terminal, so Icons works in two ways:

- **Classic console.** It loads the font while it is on, only for the window of the panel, and installs nothing.
- **Windows Terminal.** It only accepts installed fonts, so Icons installs it for your user, with a "Task Monitor" profile in the folder Windows Terminal has for that. Windows Terminal uses the profile by itself when it opens taskmon, and your other tabs keep their font. taskmon opens again in a new window the first time.

Turning it off or removing it takes away the font and the profile.

## Writing one
A module is a program that prints lines of text, and taskmon does not need to know it. See [how to write a module](https://github.com/exequiel-gualtieri/rust-terminal-task-monitor/blob/main/docs/modules.md).

## Versions and signatures
Each module has its own version. `catalog/v2/` has one signed card per module, and taskmon 0.8.0 or later lists whatever is there. `catalog/*.txt` are the cards of the first versions, for taskmon 0.5 to 0.7: they must not change.

To publish, add the texts to `modules.json` and run `pwsh -File tools/publish-module.ps1 -Id icons -Version 1.0.0` on the Windows profile that keeps the signing key. It tests, builds, publishes the file, checks it and signs its card. The key cannot be exported: losing it means a new version of taskmon with another one.

## License
Copyright © 2026 Exequiel Gualtieri. [AGPL-3.0-only](LICENSE), with the additional terms in [NOTICE](NOTICE). The font in `fonts/` belongs to Microsoft and keeps its own [SIL Open Font License](fonts/LICENSE-Cascadia.txt).
