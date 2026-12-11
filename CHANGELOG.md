# Changelog

Notable user-facing changes to Kinethera will be documented here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versioning is intended to follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

Initial 0.1.0 development cycle. No GitHub release has been published as of 2026-12-11. The entries below summarize repository history rather than claiming a released or fully validated build.

### Added

- Measured VAE decoding tile progress and ETA, with local historical timing fallback for matching inference configurations.

- Configurable Wan diffusion and text encoder precision, optional checksum-pinned Q6/Q8 downloads, backend and 720p reference profiles, sampling and memory controls, and exact local inference diagnostics.

- Native Rust Windows desktop filmmaking application with local inference and project persistence.
- Wan 2.2 TI2V 5B text-to-video and image-to-video generation, quality presets and seed, guidance and memory settings.
- Storyboard and timeline editing, reusable character portraits, camera movement, trims, fades, preview and undo/redo.
- Local Piper speech synthesis, Rhubarb portrait lip synchronization, Riffusion sound generation, procedural ambience and imported audio.
- Sequential image-conditioned take continuation and optional automatic extension to match dialogue.
- Optional RIFE frame interpolation and Real-ESRGAN neural upscaling.
- Shared job progress, elapsed time, stage ETA where measurable and cancellation.
- Portable packaging, showcase generation and package verification.
- GNU AGPL v3 licensing, third party notices, contribution guidelines, security policy and issue templates.

- Locked dependency inventory, redistribution audit and optional local license evidence collection during packaging.

### Changed

- Improved motion duration matching, transition handling and generation quality pipeline.
- Preserved stereo audio during mixing; added peak normalization, soft limiting and stereo AAC export.
- Preserved original takes until enhancement or continuation succeeds.
- Improved progress reporting for generation, enhancement, audio, export and packaging.
- Added timestamped PowerShell logs, periodic heartbeats and incremental package copy progress.
- Expanded documentation for installation, workflow, quality settings and validation.

### Fixed

- Added an English Wan negative prompt option and local Windows CJK font fallback to prevent missing Chinese glyphs in the editor.

- Fixed false native-process failures caused by unavailable exit codes in the PowerShell wrapper; reduced console progress noise and recover checksum-valid completed partial downloads.

- Avoided treating VAE initialization as final decoding.
- Include third party notices and redistribution status in portable builds.
- Improved decoding status and structured progress handling.
- Enabled verification directly from the portable package.
- Improved verification progress formatting and stage ETA reporting.

### Known limitations

- The latest quality changes still require local Windows and GPU validation.
- Generation is shot based; continuation does not guarantee identity or temporal consistency.
- Some operations cannot provide a meaningful completion percentage or ETA.
- Public binary distribution requires a complete third party license and redistribution audit.

[Unreleased]: https://github.com/multicody10/Kinethera/commits/main
