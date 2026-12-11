# Kinethera

Kinethera is a Rust film editor for Windows x64. Start Kinethera.exe from a writable folder. Keep runtime beside the executable. Inference, preview, saving and export run locally. No account or network connection is required after setup.

## First film

1. Press Space to preview the example. Use File to start a new film, open a project, or return to the example. Save with Ctrl+S. File → Collect project and media creates a separate copy with its linked media for transport.
2. Add or copy a shot on the storyboard. Use the arrow buttons to reorder shots. Drag the ruler to scrub or the right edge of a picture clip to trim. Left and right arrow keys step one frame. Ctrl+Z and Ctrl+Y undo and redo project edits.
3. In Create, enter a prompt and optionally select a reference image. Generate take replaces the shot picture and duration. Keep the default 448 × 256, 25 frames and 20 steps for a first CUDA run. The smallest preset is for testing. Wan produces 12 fps clips on a 24 fps timeline. Larger sizes and longer sequences can exceed available memory. Reduce frames and dimensions if needed. Advanced settings include the seed, guidance, VRAM budget and CPU mode.
4. Scene imports PNG, JPEG or video, sets shot duration and source trim, and controls camera travel, fades and a character layer. Import a transparent portrait once and reuse its profile across shots for an identical appearance. The optional generation setting sends the description and, in image mode, composites the portrait into the first frame. Generated faces can drift. Keep a separate portrait for dialogue. Adjust its mouth anchor and width under Character profile.
5. Audio synthesizes speech with Piper or analyzes recorded dialogue. Rhubarb drives a stylized mouth on the portrait. This does not retarget faces in live footage. Add matching ONNX and ONNX JSON voice files to runtime and restart for additional voices. Riffusion generates about five seconds of audio that loops under a shot. You can also choose native procedural ambience or import a soundtrack.
6. Export writes an MP4 with H.264 video and AAC audio. Export resolution scales the composite and does not add detail to generated clips. Shots and media imports are capped at 60 seconds. Video import uses the picture only. The editor uses one background, one portrait, one dialogue track and one sound bed per shot. An extended clip holds its last frame. Audio is mixed in mono at 24 kHz.

Regular projects reference media on disk. Retain the workspace folder, which includes take files, job logs and Recovery.kine. Completed jobs release their inference processes. Model memory is mapped and Wan uses tiled VAE processing, separate guidance passes and a default 5.5 GiB target. The target is a runtime budget, not a guaranteed memory ceiling.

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

## Runtime sources and terms

The editor uses independent local command line processes. See setup.ps1 for pinned checksums and exact download locations. Review each upstream license before redistribution or commercial use. This local package includes third party binaries and model weights with separate terms.

* [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp/tree/9e2415c) with NVIDIA CUDA 12 runtime libraries. [CUDA terms](https://docs.nvidia.com/cuda/eula/index.html).
* [Wan 2.2 TI2V 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B), [QuantStack Q4_K_M](https://huggingface.co/QuantStack/Wan2.2-TI2V-5B-GGUF), [UMT5 Q4_K_M](https://huggingface.co/city96/umt5-xxl-encoder-gguf) and [Wan VAE](https://huggingface.co/Comfy-Org/Wan_2.2_ComfyUI_Repackaged).
* [Riffusion v1](https://huggingface.co/riffusion/riffusion-model-v1) under CreativeML Open RAIL M with [FP16 weights](https://huggingface.co/webui/riffusion-model-v1). Rust reconstructs the waveform using inverse mel interpolation and Griffin Lim iterations.
* [Piper](https://github.com/rhasspy/piper/releases/tag/2023.11.14-2), [LJSpeech high voice](https://huggingface.co/rhasspy/piper-voices/blob/main/en/en_US/ljspeech/high/MODEL_CARD), [Rhubarb Lip Sync](https://github.com/DanielSWolf/rhubarb-lip-sync/releases/tag/v1.14.0) and [FFmpeg](https://ffmpeg.org/legal.html). The bundled FFmpeg build is GPL version 3 or later.
