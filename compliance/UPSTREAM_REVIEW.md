# Upstream redistribution review

Review date: 2026-12-11. Source baseline: dfc151dcdc59e91ab3ce11b39b36380f099dcc29. This is a source and terms review, not approval of an unbuilt artifact. No workflow runs or release assets existed at review time. No exact Windows DLL or model file was independently inspected.

## Core package

| Component | Evidence and conclusion | Unresolved before public distribution |
| --- | --- | --- |
| Rust and eframe | Cargo.lock has 273 registry entries across targets. epaint_default_fonts is locked at 0.31.1; default fonts are enabled. The generated Windows graph and exact crate files must be reviewed, not just the lockfile. | Check all resolved license expressions and notices, including font specific texts, asset licenses and any native dependencies. Font license collection must cover Ubuntu Light (Ubuntu Font Licence), Hack (including upstream font notices), Noto Emoji (OFL) and emoji icon assets where present. |
| stable-diffusion.cpp | [Pinned release](https://github.com/leejet/stable-diffusion.cpp/releases/tag/master-1221-9e2415c), [source](https://github.com/leejet/stable-diffusion.cpp/tree/9e2415c). MIT project license does not cover every bundled library. | Inspect actual archive entries and preserve every applicable notice; identify ggml and other exact dependency revisions and terms. |
| NVIDIA CUDA | [CUDA 12.8 EULA, distribution supplement](https://docs.nvidia.com/cuda/archive/12.8.0/eula/index.html) identifies eligible CUDA runtime, BLAS and other listed components under conditions. Versioned filenames may be eligible. This example EULA is not evidence that the packaged toolkit is 12.8. | Match DLL product versions and hashes to the applicable toolkit agreement and redistribution list. Preserve required notices and satisfy distribution conditions. Do not distribute unlisted components. |
| Wan Q4 | [QuantStack card](https://huggingface.co/QuantStack/Wan2.2-TI2V-5B-GGUF) identifies an Apache 2.0 quantization of [Wan 2.2](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B). | Verify the hash against a specific repository revision; retain original license, notices and quantization attribution. |
| UMT5 Q4 | [Conversion card](https://huggingface.co/city96/umt5-xxl-encoder-gguf) declares Apache 2.0; original [Google UMT5](https://huggingface.co/google/umt5-xxl). | Match exact revision and collect original and conversion terms. |
| Wan VAE | [Comfy Org card](https://huggingface.co/Comfy-Org/Wan-2.2) declares Apache 2.0; original upstream obligations remain. | Match actual file to revision and retain notices. |
| Riffusion FP16 | [Original model card](https://huggingface.co/riffusion/riffusion-model-v1) declares CreativeML Open RAIL M; [license](https://huggingface.co/spaces/CompVis/stable-diffusion-license), [conversion](https://huggingface.co/webui/riffusion-model-v1). | Include the applicable full license, preserve notices and modification disclosures, and convey required use restrictions to recipients. Verify exact conversion provenance. |
| Piper | [Pinned Windows release](https://github.com/rhasspy/piper/releases/tag/2023.11.14-2). Legacy MIT Piper may bundle copyleft eSpeak NG components; review [eSpeak NG source](https://github.com/espeak-ng/espeak-ng) and [ONNX Runtime](https://github.com/microsoft/onnxruntime). | Determine exact versions, complete corresponding source and build scripts for covered components, library and data licenses. MIT alone is insufficient. |
| Voice | [Voice card](https://huggingface.co/rhasspy/piper-voices/blob/main/en/en_US/ljspeech/high/MODEL_CARD); repository declares MIT. | Retain the specific voice card, license, dataset attribution and match model and JSON revision. |
| Rhubarb | [Pinned release](https://github.com/DanielSWolf/rhubarb-lip-sync/releases/tag/v1.14.0). MIT project license. | Inspect speech recognition dependencies, data and bundled notices. |
| FFmpeg | [Official license](https://ffmpeg.org/legal.html), [source license summary](https://github.com/FFmpeg/FFmpeg/blob/master/LICENSE.md). libx264 requires GPL enabled FFmpeg. [Gyan builds](https://www.gyan.dev/ffmpeg/builds/) declare GPLv3, but the workflow selects the actual runner binary, not a verified Gyan build. | Reject nonfree builds, identify vendor and exact build, corresponding source for FFmpeg and covered libraries, modifications, scripts and full notices. A version string alone is not complete corresponding source. |
| Kinethera | AGPL 3.0 only. Draft attaches exact Git source, Cargo.lock and build scripts. | Preserve this source for any distributed version; confirm any additional corresponding source obligations and dependency notices. |

## Explicit exclusions

The default portable CI package excludes optional RIFE, Real ESRGAN, higher precision models and generated showcase media. Their licensing remains unreviewed for any future package that includes them. Local setup can still install optional components; they are not approved by this review.

## Evidence requirements for each build

The release workflow records the verified download URL, pinned digest and size for each core download, archive entry inventory before deletion, Windows Cargo metadata, discovered crate license texts, toolchain and Git revision, file hashes and versions, and FFmpeg license and build configuration. Crate notices are copied into the portable folder. The private Actions artifact also contains raw Cargo metadata with runner paths; do not publish it as is. The draft attaches the file inventory and source archive. Archive checksums establish integrity, not permission.

A reviewer must reconcile every shipped binary, DLL, model and embedded asset against its terms and exact source. Record review date, reviewer, commit, package manifest SHA256, each component's applicable license, full notices and corresponding source location, including any unresolved obligations. Do not approve a changed manifest using an earlier review. Retain evidence and matching sources for the applicable distribution period. Until this is done, no public binary release is cleared.

## Practical release choice

If bundling the entire runtime cannot be cleared, publish reviewed source and let users obtain independent third party runtimes from upstream on their own machines. A future application only bootstrap package would still require review of the Rust executable and its embedded assets. Do not treat excluding model weights as automatic clearance for compiled distribution.
