# Kinethera

**A local AI filmmaking studio built in Rust for Windows.**

[![License: AGPL v3](https://img.shields.io/badge/License-AGPL%20v3-blue.svg)](LICENSE)

Kinethera combines generative video, neural image enhancement, speech synthesis, lip synchronization, sound generation and timeline editing in one desktop application. Create individual cinematic shots, assemble them into a film, and export the finished production without cloud inference, subscriptions or API keys. Internet access is required for initial setup only.

<img width="1920" height="1032" alt="Kinethera__Local_filmmaking_studio_Qgf0BZpz3J" src="https://github.com/user-attachments/assets/3d37ccab-f2ad-491b-8340-45828d93c5c1" />

## Features

| Capability | Implementation |
| --- | --- |
| Text and image to video | Wan 2.2 TI2V 5B, Q4_K_M with optional Q6_K / Q8_0 |
| Video continuation | Sequential image-conditioned generation from the preceding final frame |
| Motion interpolation | Optional RIFE v4.6, native 12 FPS to 24 FPS |
| Neural super resolution | Optional Real-ESRGAN x4 with tiled processing |
| Dialogue | Local Piper text to speech or imported recordings |
| Lip synchronization | Rhubarb mouth cues applied to reusable character portraits |
| Music and sound | Riffusion, procedural ambience and imported audio |
| Editing | Storyboard, timeline, camera movement, trimming, fades and undo/redo |
| Audio mastering | Stereo mixing, peak normalization and soft limiting |
| Export | H.264 MP4, 24 FPS, up to 1080p, stereo AAC |
| Job monitoring | Live stages, measured progress, elapsed time, estimated remaining time and cancellation |

## Getting started

### Requirements

- Windows x64 and the Rust MSVC toolchain.
- PowerShell, curl.exe and FFmpeg with libx264 on PATH.
- An NVIDIA GPU with compatible CUDA 12 drivers for GPU inference, or CPU mode for supported generation tasks.
- Optional RIFE and Real-ESRGAN require a compatible Vulkan driver.
- Sufficient RAM, VRAM and disk space for several gigabytes of model weights, generated media and a separate portable package.

An 8 GB GPU is a reasonable starting point for the quantized model with conservative settings, but is not a guaranteed minimum or performance target. Larger resolutions and longer clips may require additional memory, offloading or CPU inference. The default 5.5 GiB VRAM budget is a backend target, not a strict memory ceiling.

### Install and build

Clone the repository and run these commands in PowerShell from its root:

~~~powershell
git clone https://github.com/multicody10/Kinethera.git
cd Kinethera
cargo fetch --locked
.\setup.ps1
cargo test --release --locked --offline
cargo build --release --locked --offline
.\package.ps1
~~~

Launch the portable application:

~~~powershell
.\dist\Kinethera\Kinethera.exe
~~~

Keep the `runtime` directory beside the executable and run from a writable location. The setup script downloads the required inference engines and model weights. Core downloads use pinned checksums.

### Optional AI enhancement

Install RIFE and Real-ESRGAN for smoother motion and greater perceived detail:

~~~powershell
.\setup-quality.ps1
.\package.ps1
~~~

These optional engines add approximately 477 MB of initial archive downloads. They are distributed separately from the core runtime. Their official release URLs are pinned, but archive checksums were not available in upstream release metadata.

Once installed, enable **RIFE motion interpolation** and **Real-ESRGAN super resolution** in the Create panel. Use **Upscale existing take** to enhance previously generated footage.

### Update an existing installation

Close Kinethera, then run:

~~~powershell
git pull --ff-only
cargo test --release --locked --offline
cargo build --release --locked --offline
Copy-Item -LiteralPath target\release\kinethera.exe -Destination dist\Kinethera\Kinethera.exe -Force
~~~

This updates only the executable when the runtime is already installed and unchanged. Run the packaging script instead when runtime components or bundled files need updating.

For MSYS2, UCRT64 or Git Bash, launch PowerShell scripts explicitly:

~~~bash
powershell.exe -NoProfile -ExecutionPolicy Bypass -File ./setup-quality.ps1
powershell.exe -NoProfile -ExecutionPolicy Bypass -File ./package.ps1
~~~

### Script progress and logs

Setup, optional enhancement installation, packaging and verification print timestamped activity, periodic five-second heartbeats for long external commands, hash checks and archive extraction, and measured copy progress with transfer rate and ETA for large files. Package synchronization skips unchanged files by size and modification timestamp. Each run records its activity and native process output under `logs/`; use these files to diagnose failures. Unmeasurable operations report elapsed time rather than invented completion percentages.

If a previous setup stopped after a download reached 100%, rerun the same setup command. Existing `.part` files with matching SHA-256 are promoted without redownloading. Incomplete files remain available for resume. If checksum validation repeatedly fails, remove only the affected partial file and retry.

The process wrapper captures the actual exit code and keeps complete native stdout/stderr logs while showing concise progress in the console. A model-free PowerShell smoke test is available:

~~~powershell
.\tests\test-script-logging.ps1
~~~

## Make your first film

1. Select **File → New film**, name your project and save it as a `.kine` file.
2. Select a shot in the Storyboard. In **Create**, choose **From text** or **From image**, enter a descriptive prompt, select a quality preset and click **Generate take**.
3. In **Scene**, configure the duration, camera movement, source trim and fades. Import a transparent character portrait if the shot needs a reusable character layer.
4. In **Audio**, enter dialogue and click **Synthesize and sync**, or import a recording. Generate a Riffusion soundtrack, choose procedural ambience or import music and effects.
5. Enable **AI extend to match dialogue** to generate additional motion when dialogue exceeds the footage. Alternatively, use **Fit motion to longer shots** to retime existing frames. Use **Continue take / fill duration** to extend manually.
6. Add more shots with **+ Shot**. Reorder or duplicate shots, scrub the timeline and preview with Space.
7. Select **Export film**, choose 540p, 720p or 1080p, and click **Export MP4…**.

Example prompt:

> Wide cinematic shot of an abandoned futuristic city at night, wet pavement reflecting neon lights, drifting fog, slow forward camera movement, realistic atmospheric lighting, detailed architecture, consistent composition.

Describe the subject, action, camera movement, environment and lighting. Use a reference image when the scene's appearance matters more than unrestricted text generation.

## Generation quality

| Preset | Native resolution | Frames at 24 FPS | Approx. duration | Steps | CFG | Shift |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Draft | 256 × 160 | 13 | 0.54 s | 12 | 5 | 3 |
| Balanced | 640 × 352 | 33 | 1.38 s | 30 | 6 | 3 |
| Cinema | 832 × 480 | 49 | 2.04 s | 40 | 6 | 3 |
| Backend reference | 832 × 480 | 33 | 1.38 s | 50 | 6 | 3 |
| 720p reference | 1280 × 704 | 121 | 5.04 s | 50 | 5 | 5 |

Balanced is the default. The Backend reference profile adapts the [pinned stable-diffusion.cpp Wan 5B example](https://github.com/leejet/stable-diffusion.cpp/blob/9e2415c/docs/models/wan.md#wan22-ti2v-5b) to landscape with a fixed step count. The 720p reference profile approximates the [official Wan configuration](https://github.com/Wan-Video/Wan2.2/blob/main/wan/configs/wan_ti2v_5B.py); it still uses Euler and the selected quantized weights, not official UniPC/BF16 inference. It is very demanding and may exceed available RAM or VRAM.

Source playback defaults to 24 FPS. Selecting 12 FPS slows playback of the generated frames; optional RIFE then interpolates to the 24 FPS timeline. FPS does not itself increase the spatial detail of the model. Use 49 or 97/121 frames for longer native motion. CPU weight offloading and a 256-pixel spatial VAE tile are enabled by default (temporal tiling is optional). Offloading may increase RAM usage and latency.

Advanced controls include sampler, scheduler, flow shift, guidance, seed, VAE tiling, VRAM budget and CPU offloading. Alternative samplers/schedulers are experimental; the pinned backend does not list UniPC. The Negative prompt panel offers an English translation and the original Chinese Wan negative prompt. Kinethera uses an installed Windows CJK font as a fallback when available, without redistributing fonts. The English option remains readable even when no Chinese font is installed.

#### Higher precision models

Optional downloads keep existing weights intact. From the source checkout:

~~~powershell
.\setup.ps1 -WanQ6
# Optional alternatives, larger downloads:
.\setup.ps1 -WanQ8
.\setup.ps1 -EncoderQ8
.\package.ps1
~~~

Q6_K Wan is approximately 4.21 GB, Q8_0 Wan 5.4 GB, and Q8_0 UMT5 6.04 GB. Each download uses an upstream revision and SHA-256. Choose installed weights in Create; no automatic downloads occur. Start with Q6_K plus the existing Q4 encoder on 16 GB RAM before trying the much larger encoder. Quality and memory use remain unbenchmarked on specific hardware.

#### Controlled quality comparisons

Select Backend reference, keep seed and prompt fixed, disable enhancement and automatic continuation, and compare Q4 against Q6 or Q8 at the same resolution. Each Wan job stores its untouched `wan.avi`, `wan-inference.json` (exact CLI arguments including prompt, seed, model paths and input settings) and backend log in the workspace. Compare the raw AVI with the editor export before attributing quality loss to inference. These files may contain private prompts or local paths; review before sharing.

### Motion and enhancement pipeline

~~~mermaid
flowchart LR
    A["Text / reference image"] --> B["Wan video generation"]
    B --> C["Optional RIFE interpolation"]
    C --> D["Dialogue duration matching / continuation"]
    D --> E["Optional Real-ESRGAN"]
    E --> F["Timeline composition"]
    G["Piper / Rhubarb"] --> F
    H["Riffusion / imported audio"] --> F
    F --> I["Stereo mix and MP4 export"]
~~~

- **Continuation:** additional Wan segments use the preceding final frame as a reference. The original take is preserved until the operation succeeds. This is image conditioning, not full temporal continuation.
- **Duration matching:** automatic continuation generates more motion when dialogue is longer than the source clip. Without it, motion retiming distributes available frames across the shot. Disable Fit motion to retain the original final-frame hold behavior.
- **Interpolation:** At 12 FPS, RIFE synthesizes intermediate frames instead of merely duplicating native frames. At 24 FPS it is bypassed.
- **Super resolution:** Real-ESRGAN uses the general x4 model with 128-pixel tiles. Stored enhanced frames are capped at 1920 × 1080. Upscaling cannot recover all missing detail and may introduce artifacts or temporal flicker.
- **Transitions:** use Export → Apply soft transitions to all shots for short fades through black, or Restore hard cuts.

## Audio and characters

Piper synthesizes dialogue locally using the bundled LJSpeech voice. Additional voices can be installed by placing matching ONNX and ONNX JSON files in the runtime directory and restarting.

Import a transparent character portrait once and reuse its profile across shots. Set its mouth position and width under Character profile. Rhubarb produces mouth cues for the portrait; it does not animate the faces of characters inside generated video footage. Optional character conditioning uses the profile description and, for image generation, its composited reference portrait. Identity consistency is not guaranteed.

Riffusion generates approximately five seconds of audio from a spectrogram, reconstructed in Rust using 32 Griffin Lim iterations. The diffusion stage uses 36 steps. Sound beds loop beneath the shot.

The mixer preserves imported stereo tracks, normalizes source peaks with capped gain and applies a soft limiter targeting approximately −1 dBFS sample peaks. Generated voices and Riffusion tracks are mono sources. Audio is mixed at 24 kHz and converted to 48 kHz stereo AAC at 192 kbps on export; conversion does not restore missing high frequencies.

## Progress and cancellation

Background jobs share a progress window with the current stage, elapsed time, measured completion percentage, stage ETA where available and cancellation.

Wan and Riffusion report denoising steps and sampling speed. Waveform reconstruction, Rhubarb analysis, media conversion, frame enhancement, soundtrack mixing and rendering report measurable work. Media conversion requires a known input duration for percentage estimates. Piper synthesis, model initialization and finalization may only report elapsed time. ETAs cover the current stage rather than the entire pipeline.

## Projects and export

Projects reference local assets. Keep the `workspace` directory, which contains generated takes, logs and `Recovery.kine`. **File → Collect project and media…** creates a separate copy with its linked media for transport.

| Output | Specification |
| --- | --- |
| Container | MP4 |
| Video codec | H.264, CRF 15 |
| Frame rate | 24 FPS |
| Resolutions | 960 × 540, 1280 × 720, 1920 × 1080 |
| Audio | Stereo AAC, 48 kHz, 192 kbps |

Export resolution controls the final composition; it does not independently generate more detail.

| Shortcut | Action |
| --- | --- |
| Space | Play / pause |
| Left / right arrow | Step one frame |
| Ctrl + S | Save |
| Ctrl + Z | Undo |
| Ctrl + Y | Redo |

## Validation

Run unit tests before rebuilding:

~~~powershell
cargo test --release --locked --offline
~~~

The executable supports command-line verification modes. Use fresh output directories:

| Mode | Purpose |
| --- | --- |
| `--verify` | Speech, mouth cues, project round trip and MP4 export |
| `--text-test` | Verification plus text to video |
| `--image-test` | Verification plus image to video |
| `--showcase` | Full example with Wan, Piper, Rhubarb and Riffusion |
| `--verify-package` | Reopen and export bundled showcase; check media containment |

Generate the showcase, then package and verify:

~~~powershell
Start-Process -FilePath .\target\release\kinethera.exe -ArgumentList '--showcase','validation\showcase' -Wait
.\package.ps1 -Verify
~~~

The verification scripts check process exit status, result logs and complete audio/video decoding with bundled FFmpeg. Package verification does not regenerate Wan or Riffusion media or independently test the optional neural enhancement engines. To verify without a bundled example, use:

~~~powershell
.\verify-package.ps1 -SkipShowcase
~~~

Generated `runtime`, `target`, `dist`, `workspace` and `validation` directories are excluded from Git. A source checkout is not a prebuilt package. Do not delete your existing runtime or workspace when updating.

## Current limitations

- Shot based editing, rather than automatic screenplay to complete movie generation.
- One background, one portrait, one dialogue track and one sound bed per shot.
- Shots and media imports are limited to 60 seconds; imported video uses picture only.
- Last-frame-conditioned continuation may change scene geometry, lighting, identity or movement at segment boundaries.
- Neural enhancement may introduce artifacts and is optional.
- Generated audio is limited by the Riffusion spectrogram model and mono synthesis.
- The latest quality changes require local Windows and GPU validation; performance and visual quality are hardware and prompt dependent.

## License

Kinethera's original source code is licensed under the [GNU Affero General Public License, version 3](LICENSE) (SPDX: `AGPL-3.0-only`).

You may use Kinethera for personal or commercial filmmaking, modify its source, and redistribute it in accordance with the AGPL. Distribution of covered software requires corresponding source under the applicable license terms. Modified versions that support remote network interaction must also comply with the source offer requirements in section 13.

This license covers Kinethera's original code, not the independent third party models, binaries, dependencies or media used with it. Their respective terms continue to apply. The AGPL does not automatically impose its terms on films generated with Kinethera; rights to generated content depend on the applicable model terms and other rights.

For the full legal terms, see [LICENSE](LICENSE).

## Runtime components and licenses

Kinethera runs independent local inference and media processing executables. Review upstream licensing and redistribution terms before distributing bundled binaries or weights.

| Component | Source |
| --- | --- |
| Inference | [stable-diffusion.cpp (9e2415c)](https://github.com/leejet/stable-diffusion.cpp/tree/9e2415c), [CUDA terms](https://docs.nvidia.com/cuda/eula/index.html) |
| Video | [Wan 2.2 TI2V 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B), [QuantStack GGUF](https://huggingface.co/QuantStack/Wan2.2-TI2V-5B-GGUF), [UMT5 GGUF](https://huggingface.co/city96/umt5-xxl-encoder-gguf), [Wan VAE](https://huggingface.co/Comfy-Org/Wan_2.2_ComfyUI_Repackaged) |
| Frame interpolation | [RIFE NCNN Vulkan](https://github.com/nihui/rife-ncnn-vulkan/releases/tag/20221029) |
| Super resolution | [Real-ESRGAN NCNN Vulkan](https://github.com/xinntao/Real-ESRGAN/releases/tag/v0.2.5.0) |
| Sound | [Riffusion v1](https://huggingface.co/riffusion/riffusion-model-v1), [FP16 weights](https://huggingface.co/webui/riffusion-model-v1); CreativeML Open RAIL M |
| Speech | [Piper](https://github.com/rhasspy/piper/releases/tag/2023.11.14-2), [LJSpeech voice model card](https://huggingface.co/rhasspy/piper-voices/blob/main/en/en_US/ljspeech/high/MODEL_CARD) |
| Lip sync | [Rhubarb Lip Sync](https://github.com/DanielSWolf/rhubarb-lip-sync/releases/tag/v1.14.0) |
| Media | [FFmpeg](https://ffmpeg.org/legal.html); license varies by actual build configuration; GPL-enabled builds require GPL compliance |

See `setup.ps1` and `setup-quality.ps1` for exact download locations and runtime configuration.

### Redistribution and license audit

Local portable packages are not automatically cleared for redistribution. See [third party notices](THIRD_PARTY_NOTICES.md) and the [redistribution audit](compliance/REDISTRIBUTION_AUDIT.md). Run `.\package.ps1 -Audit` to collect target-specific dependency license records, discovered notices, exact package hashes and FFmpeg build configuration under `validation/`. The audit collects evidence; it does not certify redistribution permission. Until review is complete, publish reviewed source rather than full portable binaries or model bundles. The [Portable Release workflow](https://github.com/multicody10/Kinethera/actions/workflows/portable-release.yml) automatically runs the evidence collection and includes discovered crate notices in its private draft. Select the audit_only input to collect the evidence without creating a draft. See the [upstream review](compliance/UPSTREAM_REVIEW.md).

### VAE decoding progress

Wan's pinned inference backend reports completed spatial tiles. During output decoding, Kinethera displays the current tile pass, average seconds per tile and stage ETA as soon as measurable events arrive. Before the first tile, or when the backend provides no tile telemetry, matching successful local runs can supply an explicitly labeled historical estimate of decoding plus finalization. Timing history is saved under `workspace/decoding-history/`, keyed by local backend invocation and executable metadata (excluding prompts, seeds and input/output paths). Clear that directory after significant GPU or driver changes if estimates become stale. Unobserved work never receives a fabricated completion percentage; the first run or an overdue estimate falls back to elapsed time. A retry may reset the tile count, and temporal work inside a spatial tile is not separately measured.
