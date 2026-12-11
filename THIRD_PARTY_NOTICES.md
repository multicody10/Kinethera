# Third Party Notices

Kinethera's original source is licensed under [GNU AGPL v3 only](LICENSE). Independent dependencies, executables, models, fonts and media retain their own copyright and license terms. Their inclusion or use does not relicense them under the AGPL.

This inventory describes the source checkout and runtime selected by [setup.ps1](setup.ps1), [setup-quality.ps1](setup-quality.ps1) and [package.ps1](package.ps1). It is not a complete binary distribution license bundle or a certification of redistribution rights. Upstream notices and licenses control where this summary differs.

## Rust dependencies

Direct dependencies as resolved in [Cargo.lock](Cargo.lock):

| Component | Locked version | Upstream license |
| --- | --- | --- |
| [eframe](https://crates.io/crates/eframe/0.31.1) | 0.31.1 | MIT OR Apache-2.0 |
| [serde](https://crates.io/crates/serde/1.0.229) | 1.0.229 | MIT OR Apache-2.0 |
| [serde_json](https://crates.io/crates/serde_json/1.0.154) | 1.0.154 | MIT OR Apache-2.0 |
| [anyhow](https://crates.io/crates/anyhow/1.0.104) | 1.0.104 | MIT OR Apache-2.0 |
| [hound](https://crates.io/crates/hound/3.5.1) | 3.5.1 | Apache-2.0 |
| [image](https://crates.io/crates/image/0.25.10) | 0.25.10 | MIT OR Apache-2.0 |
| [windows-sys](https://crates.io/crates/windows-sys/0.59.0) | 0.59.0 | MIT OR Apache-2.0 |

Transitive crates, bundled fonts (including those enabled through eframe), and platform-specific dependencies have additional notices. Consult their exact published packages and license files. Multiple versions of a dependency may occur in the lockfile.

## Local executable runtimes

| Component and selected release | Upstream project / terms |
| --- | --- |
| stable-diffusion.cpp, master-1221-9e2415c, CUDA 12 x64 | [Source at 9e2415c](https://github.com/leejet/stable-diffusion.cpp/tree/9e2415c), MIT project license; included libraries retain their own terms. |
| NVIDIA CUDA runtime DLLs from the stable-diffusion.cpp release | [CUDA EULA and redistribution terms](https://docs.nvidia.com/cuda/eula/index.html); only components authorized for redistribution may be shipped. |
| Piper 2023.11.14-2 | [Pinned release](https://github.com/rhasspy/piper/releases/tag/2023.11.14-2); legacy Piper project license is MIT. Bundled speech libraries and data have separate licenses, including applicable eSpeak NG copyleft terms. |
| Rhubarb Lip Sync 1.14.0 | [Pinned release](https://github.com/DanielSWolf/rhubarb-lip-sync/releases/tag/v1.14.0); MIT project license and bundled dependency notices. |
| RIFE NCNN Vulkan 20221029 (optional) | [Pinned release](https://github.com/nihui/rife-ncnn-vulkan/releases/tag/20221029); MIT project license; check model and ncnn notices in the archive. |
| Real-ESRGAN NCNN Vulkan v0.2.5.0 (optional) | [Pinned release](https://github.com/xinntao/Real-ESRGAN/releases/tag/v0.2.5.0); Real-ESRGAN project is BSD-3-Clause; inspect actual executable, weights and bundled dependencies. |
| FFmpeg selected from PATH at packaging time | [FFmpeg legal information](https://ffmpeg.org/legal.html); license depends on the actual build and configuration. GPL-enabled builds (including typical libx264 builds) require applicable GPL compliance. Do not redistribute a non-redistributable build. |

## Model weights and data

| Runtime file | Source / terms |
| --- | --- |
| wan.gguf; optional wan-q6.gguf and wan-q8.gguf | [QuantStack Wan2.2-TI2V-5B GGUF](https://huggingface.co/QuantStack/Wan2.2-TI2V-5B-GGUF), a conversion of [Wan-AI Wan2.2-TI2V-5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B); Apache-2.0 as declared by the model publisher. |
| umt5.gguf; optional umt5-q8.gguf | [city96 UMT5 XXL encoder GGUF](https://huggingface.co/city96/umt5-xxl-encoder-gguf), derived from [Google UMT5 XXL](https://huggingface.co/google/umt5-xxl); both publisher model cards declare Apache-2.0. |
| vae.safetensors | [Comfy-Org Wan 2.2 repackaged VAE](https://huggingface.co/Comfy-Org/Wan_2.2_ComfyUI_Repackaged); repackager declares Apache-2.0; preserve applicable original notices. |
| riffusion.safetensors | [webui Riffusion FP16 conversion](https://huggingface.co/webui/riffusion-model-v1), derived from [Riffusion v1](https://huggingface.co/riffusion/riffusion-model-v1); CreativeML Open RAIL M, including its use and redistribution conditions. |
| ljspeech.onnx and ljspeech.onnx.json | [Piper LJSpeech high voice](https://huggingface.co/rhasspy/piper-voices/tree/main/en/en_US/ljspeech/high); repository declares MIT; the [voice model card](https://huggingface.co/rhasspy/piper-voices/blob/main/en/en_US/ljspeech/high/MODEL_CARD) identifies the dataset as public domain. Check voice-specific terms for any replacement voice. |
| Optional RIFE and Real-ESRGAN weights | Included in the optional archives listed above; verify actual model files and applicable licenses separately from inference engine code. |

The core setup script specifies SHA-256 hashes for its downloads. Optional enhancement releases are pinned by URL but do not currently have pinned archive hashes. Neither pinning nor checksum verification establishes redistribution permission.

## Before distributing a portable build

- Audit the full resolved dependency tree for the Windows release target, including embedded fonts. Collect the required copyright notices and license texts. Tools such as cargo-about can help generate a crate inventory, but do not cover all external runtimes.
- Audit the actual extracted archives, binaries, DLLs and model weights. Preserve upstream license texts, attribution, notices and applicable model restrictions.
- Record the exact FFmpeg executable version, build configuration, provenance and license. Meet applicable corresponding source obligations for FFmpeg, libx264 and other copyleft components.
- Meet the AGPL corresponding source requirements for Kinethera itself and any other applicable source distribution obligations. Include source or a compliant source offer where the governing license permits it.
- Verify that the selected CUDA runtime files may be redistributed under the applicable NVIDIA terms.
- Include this inventory and the complete required license materials in the distributed package. Review any included example media, images, recordings and other assets for redistribution rights.

The portable release workflow collects the exact Windows crate notice files and copies them into the portable package's licenses directory. It also attaches the exact file inventory and source archive. The upstream review and actual artifact evidence are separate; the workflow does not automatically collect all required external runtime and model license materials or approve distribution. Run `package.ps1 -Audit` or `audit-licenses.ps1` from a source checkout to collect local evidence. See [the audit and release checklist](compliance/REDISTRIBUTION_AUDIT.md). A source repository and a locally assembled package are not equivalent to a cleared public binary release.

Generated films are not automatically covered by the AGPL merely because Kinethera was used to create them. Model terms, input media rights and other applicable rights remain relevant.
