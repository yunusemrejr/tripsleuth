## Changes in 0.2.0

Scope trip analysis to selected signals and explain exclusions in JSON.

For one production line, try `tripsleuth recording.csv --include "line1*" --ignore test --trip "2026-01-01 01:40:00"`. Filtering happens before trip estimation, so supply the recorded trip time if you have it. JSON now records the trip source and signals that could not be judged.

Reports now include section links and a responsive layout. The installers recognise Apple Silicon under Rosetta and Windows on ARM under emulation.

## Download

| System | File |
| --- | --- |
| Windows (Intel/AMD) | `tripsleuth-windows-x64.exe` |
| Windows (ARM) | `tripsleuth-windows-arm64.exe` |
| macOS (Apple Silicon) | `tripsleuth-macos-arm64.tar.gz` |
| macOS (Intel) | `tripsleuth-macos-x64.tar.gz` |
| Linux (Intel/AMD, any distribution) | `tripsleuth-linux-x64.tar.gz` |
| Linux (ARM 64-bit, any distribution) | `tripsleuth-linux-arm64.tar.gz` |
| Linux (ARM 32-bit, e.g. older Raspberry Pi and gateways) | `tripsleuth-linux-armv7.tar.gz` |

`SHA256SUMS` lists the checksum of every file. Each file also carries a build
provenance attestation: `gh attestation verify <file> --repo yunusemrejr/tripsleuth`.

Install and first steps: see the [README](https://github.com/yunusemrejr/tripsleuth#readme).
