# Contributing to Kinethera

Kinethera is a local AI filmmaking studio written in Rust for Windows. Contributions that improve generation quality, responsiveness, reliability, resource efficiency and editing usability are welcome.

## Getting started

Use Windows x64, the Rust MSVC toolchain, PowerShell and FFmpeg with libx264 available on PATH. GPU inference requires a compatible NVIDIA CUDA 12 driver; optional enhancement requires Vulkan support.

~~~powershell
git clone https://github.com/multicody10/Kinethera.git
cd Kinethera
cargo fetch --locked
.\setup.ps1
cargo test --release --locked --offline
cargo build --release --locked --offline
~~~

Run optional `.\setup-quality.ps1` for RIFE and Real-ESRGAN. See [README.md](README.md) for workflow, presets and hardware considerations. Do not delete an existing runtime or workspace when updating.

## Issues and changes

Search existing issues before opening a report. Use the bug or feature template and report the exact commit or build, hardware, relevant settings, steps to reproduce and sanitized logs. Report vulnerabilities privately according to [SECURITY.md](SECURITY.md).

For pull requests:

1. Create a branch from the current main branch (fork first if you do not have write access).
2. Keep changes focused. Explain the problem, approach, tradeoffs and user-facing impact.
3. Add or update tests for behavior changes, including failure paths where practical.
4. Format code and run the appropriate checks below. Clearly identify checks that you could not run.
5. Update the README and changelog for user-facing changes and third party notices for dependency or runtime changes.
6. Open a pull request with a concise description, linked issues, test results and relevant screenshots or sanitized media.

## Engineering guidelines

- Preserve local inference and offline operation after setup; discuss changes that introduce network dependencies first.
- Keep GPU memory, CPU memory, disk usage and inference latency in mind. Do not introduce unnecessary model downloads or silently reduce output quality.
- Keep long-running operations off the UI thread. Support cancellation, useful stage progress, measured percentages and honest estimates. Never invent an ETA when total work is unknown.
- Preserve existing project data and media on failure. Account for malformed input, missing runtime files, failed external processes and safe recovery.
- PowerShell scripts should use the shared logging helpers, report meaningful progress and surface actionable failures.
- Prefer targeted changes, existing abstractions and clear Rust error handling. Avoid unrelated reformatting and unnecessary dependencies.
- Never commit runtime weights, builds, generated media, workspace projects, private logs, secrets or credentials.

## Validation

~~~powershell
cargo fmt --all -- --check
cargo clippy --all-targets --locked --offline
cargo test --release --locked --offline
cargo build --release --locked --offline
~~~

For runtime changes, exercise the appropriate command-line verification modes in the README. Use fresh validation directories. For packaging changes, generate a showcase and run:

~~~powershell
Start-Process -FilePath .\target\release\kinethera.exe -ArgumentList '--showcase','validation\showcase' -Wait
.\package.ps1 -Verify
~~~

For generation changes, include the backend, GPU/VRAM, driver, model, prompt, seed, preset, dimensions, frame count, sampling steps and relevant time or memory measurements. Distinguish automated tests, local GPU tests and visual inspection. Do not claim tests passed if they were not run.

## Licensing

By submitting a contribution for inclusion, you agree that your contribution may be distributed under the project's [AGPL-3.0-only license](LICENSE). Submit only material you have the right to contribute, preserve applicable third party notices, and disclose any new external license or model restrictions. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Keep discussions constructive and focused on technical merit.
