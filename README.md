# Kinethera

Kinethera is a Rust film editor for Windows x64. Start Kinethera.exe from a writable folder. Keep runtime beside the executable. Inference, preview, saving and export run locally. No account or network connection is required after setup.

<img width="1920" height="1032" alt="Kinethera__Local_filmmaking_studio_Qgf0BZpz3J" src="https://github.com/user-attachments/assets/3d37ccab-f2ad-491b-8340-45828d93c5c1" />


## First film

1. Press Space to preview the example. Use File to start a new film, open a project, or return to the example. Save with Ctrl+S. File → Collect project and media creates a separate copy with its linked media for transport.
2. Add or copy a shot on the storyboard. Use the arrow buttons to reorder shots. Drag the ruler to scrub or the right edge of a picture clip to trim. Left and right arrow keys step one frame. Ctrl+Z and Ctrl+Y undo and redo project edits.
3. In Create, enter a prompt and optionally select a reference image. Generate take replaces the shot picture and duration. Keep the default 448 × 256, 25 frames and 30 steps for a first CUDA run. The smallest preset is for testing. Wan produces 12 fps clips on a 24 fps timeline. Larger sizes and longer sequences can exceed available memory. Reduce frames and dimensions if needed. Advanced settings include the seed, guidance, VRAM budget and CPU mode.
4. Scene imports PNG, JPEG or video, sets shot duration and source trim, and controls camera travel, fades and a character layer. Import a transparent portrait once and reuse its profile across shots for an identical appearance. The optional generation setting sends the description and, in image mode, composites the portrait into the first frame. Generated faces can drift. Keep a separate portrait for dialogue. Adjust its mouth anchor and width under Character profile.
5. Audio synthesizes speech with Piper or analyzes recorded dialogue. Rhubarb drives a stylized mouth on the portrait. This does not retarget faces in live footage. Add matching ONNX and ONNX JSON voice files to runtime and restart for additional voices. Riffusion generates about five seconds of audio that loops under a shot. You can also choose native procedural ambience or import a soundtrack.
6. Export writes an MP4 with H.264 video and AAC audio. Export resolution scales the composite; optional Real-ESRGAN enhances source footage before export. Shots and media imports are capped at 60 seconds. Video import uses the picture only. The editor uses one background, one portrait, one dialogue track and one sound bed per shot. Extended clips fit existing motion to the shot by default, unless Fit motion is disabled. Audio is mixed in stereo at 24 kHz and exported as 48 kHz stereo AAC; mono voices and generated music remain mono sources.

Regular projects reference media on disk. Retain the workspace folder, which includes take files, job logs and Recovery.kine. All background operations show the active stage, elapsed time and cancellation. Wan and Riffusion report denoising steps and sampling speed; Riffusion waveform reconstruction, Rhubarb lip analysis, FFmpeg media conversion, soundtrack mixing and MP4 rendering report measured progress and stage ETA. Media conversion requires a known input duration for a percentage. Piper synthesis, model loading and finalization show elapsed time when no reliable percentage is available. Estimates describe the current stage rather than the whole pipeline. Completed jobs release their inference processes. Model memory is mapped and Wan uses tiled VAE processing, separate guidance passes and a default 5.5 GiB target. The target is a runtime budget, not a guaranteed memory ceiling.

## Build and validate

Use the Windows MSVC Rust toolchain, PowerShell, curl.exe and FFmpeg with libx264 on PATH. The initial dependency fetch and setup require internet access. From the repository root run the following commands.

~~~powershell
cargo fetch --locked
.\setup.ps1
cargo test --release --offline
cargo build --release --offline
.\package.ps1
~~~

The package is written to dist\Kinethera. Run the executable with --verify and a fresh output folder for speech, animation, project round trip and MP4 checks. Use --text-test or --image-test to also generate a Wan shot. Use --showcase validation\showcase before packaging to include an example with Wan, Piper, Rhubarb and Riffusion. These modes write result.log inside the chosen folder. Wait for the process to exit. The application is a Windows GUI executable.

### Finish and verify an existing local build

If setup and showcase generation have already completed, reuse those files rather than downloading the runtime again. Run from the repository root:

~~~powershell
.\package.ps1 -Verify
~~~

This rebuilds the executable, bundles the existing runtime and showcase, then starts the packaged executable from a different working directory. It verifies speech and lip sync, project save/load, bundled showcase media containment, export, and full audio/video decoding with bundled FFmpeg. The tests do not regenerate Wan or Riffusion; use the generation modes above on suitable hardware to test inference. To recheck an already updated package without rebuilding, run `.\verify-package.ps1` (or supply `-Package` with a different folder). `-SkipShowcase` permits testing a package without a generated showcase, but does not validate that example.

Generated `runtime`, `target`, `dist`, `workspace` and `validation` directories are intentionally ignored by Git. A source checkout does not contain a prebuilt offline package. Preserve your local runtime and showcase; follow setup and packaging instructions to reconstruct them on another machine. Do not commit the model weights or publish a bundled release without reviewing redistribution terms.

## Runtime sources and terms

The editor uses independent local command line processes. See setup.ps1 for pinned checksums and exact download locations. Review each upstream license before redistribution or commercial use. This local package includes third party binaries and model weights with separate terms.

* [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp/tree/9e2415c) with NVIDIA CUDA 12 runtime libraries. [CUDA terms](https://docs.nvidia.com/cuda/eula/index.html).
* [Wan 2.2 TI2V 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B), [QuantStack Q4_K_M](https://huggingface.co/QuantStack/Wan2.2-TI2V-5B-GGUF), [UMT5 Q4_K_M](https://huggingface.co/city96/umt5-xxl-encoder-gguf) and [Wan VAE](https://huggingface.co/Comfy-Org/Wan_2.2_ComfyUI_Repackaged).
* [Riffusion v1](https://huggingface.co/riffusion/riffusion-model-v1) under CreativeML Open RAIL M with [FP16 weights](https://huggingface.co/webui/riffusion-model-v1). Rust reconstructs the waveform using inverse mel interpolation and Griffin Lim iterations.
* [Piper](https://github.com/rhasspy/piper/releases/tag/2023.11.14-2), [LJSpeech high voice](https://huggingface.co/rhasspy/piper-voices/blob/main/en/en_US/ljspeech/high/MODEL_CARD), [Rhubarb Lip Sync](https://github.com/DanielSWolf/rhubarb-lip-sync/releases/tag/v1.14.0) and [FFmpeg](https://ffmpeg.org/legal.html). The bundled FFmpeg build is GPL version 3 or later.


## Quality and motion continuity

Use Balanced (448 × 256, 25 frames, 30 steps) first on an 8 GB GPU. Cinema and Maximum increase native resolution and sampling steps substantially and may require more memory or CPU offload. Quality is prompt and hardware dependent. Draft is only for quick pipeline tests.

Create → AI extend to match dialogue automatically generates further Wan image-conditioned segments using the last frame when spoken dialogue exceeds the available motion. Continue take / fill duration extends an existing clip to its timeline length, or appends another segment when the timeline is already full. Continuation conditions on a still frame, not the full motion history, so cuts, drift or changes in velocity can remain. Generation runs sequentially and may be expensive. Disable auto extension to use the motion retiming fallback. Fit motion in Scene spreads available frames over a longer shot instead of holding the final frame; it is not AI motion generation. Existing projects load with fit motion enabled.

Optional local neural enhancement (Windows Vulkan, approximately 477 MB initial archives):
~~~powershell
.\setup-quality.ps1
.\package.ps1
~~~
Enable RIFE motion interpolation before generating a take, or Real-ESRGAN super resolution to enhance generated footage. Upscale existing take enhances footage without regenerating it. RIFE converts native 12 fps footage to 24 fps with synthesized intermediate frames; Real-ESRGAN uses the general x4 model with 128-pixel tiles and caps stored frames at 1920 × 1080. Both may introduce artifacts and require a compatible Vulkan driver. Progress and ETA are derived from the number of output frames produced. Optional downloads are pinned to official releases but upstream archive checksums were not available in release metadata; review the upstream terms before redistribution. These tools are not installed by default.

Export → Apply soft transitions to all shots adds short fades through black; Restore hard cuts removes them. The stereo mixer preserves imported stereo tracks, normalizes source peaks with capped gain and limits sample peaks to approximately -1 dBFS and uses higher export bitrate. Generated audio remains based on the Riffusion mono spectrogram model; 32 reconstruction iterations and 36 diffusion steps trade time for quality. Output sample-rate conversion does not recover missing frequencies.
