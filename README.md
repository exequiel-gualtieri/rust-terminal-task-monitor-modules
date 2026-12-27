# Task Monitor modules

Modules for [Rust Terminal Task Monitor](https://github.com/exequiel-gualtieri/rust-terminal-task-monitor). They are not the program itself: install them from its Settings (`S`), in *Available modules*.

| Module | What it adds |
|---|---|
| `disk` | What the disks read and write |
| `network` | Data received and sent, in MiB/s or Mbit/s |
| `npu` | Use and memory of the neural processor, in its own graph. Without an NPU it only says so |
| `numbers` | The percentage of each graph in large figures, over its corner. Needs taskmon 0.9.0 or later |
| `battery` | Charge, time left and power of a laptop. From taskmon 0.9.0, a view with the last 24 hours, its health by month, the average power and how long it really lasts, and its cycles, energy mode and serial number |
| `space` | What is free on each drive |
| `memory` | Committed and cached memory, and the compressed one on the RAM graph |
| `processes` | One more column in the list: read and written, GPU memory, NPU, connections, threads or handles |
| `latency` | A ping per second to the router, or to 1.1.1.1, 8.8.8.8 or 9.9.9.9 if you choose it, and lost answers |
| `themes` | Four more color themes: Forest, Dusk, Frost and Paper |

They work on 64-bit Windows 10 and 11, without administrator rights or telemetry. Only Latency uses the network, for its pings. The other ones that measure something only read what Windows already counts.

The icons are now part of taskmon, from version 0.9.0. The `icons` module stays in the catalog for the versions before.

## Writing one
A module is a program that prints lines of text, and taskmon does not need to know it. See [how to write a module](https://github.com/exequiel-gualtieri/rust-terminal-task-monitor/blob/main/docs/modules.md).

## Versions and signatures
Each module has its own version. `catalog/v2/` has one signed card per module, and taskmon 0.8.0 or later lists whatever is there. `catalog/*.txt` are the cards of the first versions, for taskmon 0.5 to 0.7: they must not change.

To publish, add the texts to `modules.json` and run `pwsh -File tools/publish-module.ps1 -Id disk -Version 1.0.0` on the Windows profile that keeps the signing key. It tests, builds, publishes the file, checks it and signs its card. The key cannot be exported: losing it means a new version of taskmon with another one.

## License
Copyright © 2026 Exequiel Gualtieri. [AGPL-3.0-only](LICENSE), with the additional terms in [NOTICE](NOTICE).
