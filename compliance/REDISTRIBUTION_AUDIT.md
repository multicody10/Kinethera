# Redistribution audit

Reviewed 2026-12-11 against commit dfc151dcdc59e91ab3ce11b39b36380f099dcc29. See [upstream redistribution review](UPSTREAM_REVIEW.md) for verified public terms, artifact requirements and current exclusions.

**Status: source publication and local builds are distinct from public binary distribution. The complete portable package is not cleared for redistribution.** This is technical license due diligence, not a legal opinion.

## Scope and evidence

- Cargo.lock contains 273 third party package entries across all targets, catalogued in [locked-crates.tsv](locked-crates.tsv). This includes mutually exclusive platform dependencies; it is not the Windows runtime count. Registry checksums are copied from the lockfile, not independently reverified.
- The exact resolved Windows x64 MSVC graph, crate license expressions and actual license files require a local Cargo cache. Run the audit script below; do not infer compatibility from the direct dependency list.
- The selected external downloads are declared in setup.ps1 and setup-quality.ps1. The actual extracted DLLs, executables, model files, optional archives, fonts and sample media have not been inspected in this review. Public upstream license metadata establishes candidate terms, not artifact-specific clearance.

## Findings and disposition

| Item | Evidence | Remaining release requirement |
| --- | --- | --- |
| Rust crates and embedded fonts | Locked inventory; use cargo metadata for Windows graph | Review all SPDX expressions and chosen alternatives; include applicable full copyright and license texts, font licenses (e.g. OFL where applicable) and asset notices. Investigate missing or custom terms. |
| stable-diffusion.cpp at 9e2415c | [Project license](https://github.com/leejet/stable-diffusion.cpp/blob/master/LICENSE), MIT | Inspect exact release archive and ggml/submodule/third party notices. Record matching revision and build provenance. |
| CUDA 12 DLL archive | [NVIDIA CUDA EULA](https://docs.nvidia.com/cuda/eula/index.html) | Identify exact toolkit versions, every DLL and applicable version-specific redistribution list and conditions; do not assume every CUDA file is redistributable. Keep required NVIDIA notices. |
| Wan TI2V GGUF | [QuantStack model card](https://huggingface.co/QuantStack/Wan2.2-TI2V-5B-GGUF), Apache-2.0 | Preserve license, copyright, applicable NOTICE and conversion attribution; match the pinned SHA-256 to upstream revision. |
| UMT5 GGUF | [city96 card](https://huggingface.co/city96/umt5-xxl-encoder-gguf), [Google card](https://huggingface.co/google/umt5-xxl), Apache-2.0 | Preserve applicable license and notices for original and conversion. |
| Wan VAE | [Comfy-Org card](https://huggingface.co/Comfy-Org/Wan_2.2_ComfyUI_Repackaged), Apache-2.0 | Verify exact file provenance and preserve applicable license/NOTICE. |
| Riffusion FP16 | [Original model card](https://huggingface.co/riffusion/riffusion-model-v1), [conversion](https://huggingface.co/webui/riffusion-model-v1) | CreativeML Open RAIL M is not unrestricted: include full license, retain notices, disclose modifications where applicable and carry required use restrictions into downstream distribution terms. Confirm conversion provenance. |
| Piper Windows release | [Pinned release](https://github.com/rhasspy/piper/releases/tag/2023.11.14-2), legacy MIT project | Inspect archive, including eSpeak NG GPL components, ONNX Runtime and phonemizer; provide required corresponding source for covered components, build scripts and notices. |
| LJSpeech voice | [Voice-specific model card](https://huggingface.co/rhasspy/piper-voices/blob/main/en/en_US/ljspeech/high/MODEL_CARD), repository MIT | Preserve voice terms, attribution and dataset information; verify exact model. |
| Rhubarb | [Pinned release](https://github.com/DanielSWolf/rhubarb-lip-sync/releases/tag/v1.14.0) | Collect MIT and bundled dependency terms, including speech recognition libraries and data. |
| RIFE NCNN Vulkan | [Project MIT license](https://github.com/nihui/rife-ncnn-vulkan/blob/master/LICENSE) | Check exact archive and model/ncnn/shader dependency notices; pin an independently verified archive hash before redistribution. |
| Real-ESRGAN NCNN Vulkan | [Executable project license](https://github.com/xinntao/Real-ESRGAN-ncnn-vulkan/blob/master/LICENSE) | Review NCNN implementation terms separately from [original Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN), weights and dependencies; verify archive checksum. |
| FFmpeg from PATH | [Official legal guidance](https://ffmpeg.org/legal.html) | Record exact build and vendor. GPL-enabled builds typically required for libx264; version depends on build flags. Reject --enable-nonfree. Collect exact corresponding source, modifications, build scripts and applicable license texts. |
| Kinethera | AGPL-3.0-only | Distribute exact corresponding source for covered executable, including relevant build scripts, with the license and notices, via a compliant mechanism. |
| Example film/media | Local showcase, user-generated assets | Confirm rights and model terms; remove unreviewed media from distribution. |

## Collect evidence on Windows

From the repository root, with the Rust MSVC toolchain, fetched crates and a locally built portable package:

~~~powershell
cargo fetch --locked
.\package.ps1 -Audit
~~~

For an existing package:

~~~powershell
.\audit-licenses.ps1
~~~

Output is under validation/license-audit-*. It includes the target-filtered Cargo graph, crate CSV, discovered license files, a hash/size/version inventory of every packaged file, package notices, FFmpeg build/license output and an open review list. The dependency walk conservatively includes build and development dependencies reachable in the resolved graph. Review what actually ships, including embedded assets not found by filename matching. The raw Cargo metadata may contain private local paths; sanitize evidence before sharing it publicly.

The script does not download external license files, approve licenses, establish matching source provenance or certify completeness. All findings require manual review, particularly any crate whose SPDX metadata or notices are missing. Do not treat an exit code of zero as clearance.

## Automated release evidence

The manually dispatched [Portable Release workflow](../.github/workflows/portable-release.yml) collects the exact package audit before creating a draft. Select audit_only to build and collect evidence without creating a release. Download the redistribution-evidence Actions artifact to inspect the exact runtime download and archive inventory, Windows Cargo graph, collected notices, binary hashes and versions, and FFmpeg evidence. Evidence is retained for seven days in Actions; retain the reviewed evidence separately for any eventual distribution. Every draft includes discovered crate notices, the source archive and an exact file manifest. An FFmpeg build with --enable-nonfree is rejected. A successful workflow is not an approval.

The source review is complete for the listed core categories; artifact review is still open because no completed build or actual archive evidence was available at review time. Optional engines and showcase assets remain outside the CI release scope.

## Release strategy

Until artifact review is complete, publish only reviewed source (no compiled packages, third party binaries, weights or example media). Let users obtain third party runtimes through the documented local setup workflow and supply their own FFmpeg installation. The source archive should be created from a reviewed committed revision, e.g. `git archive --format=zip --output=Kinethera-source.zip HEAD`. Review the tracked file list first. This avoids redistributing the external runtime artifacts but does not waive license requirements for any third party material actually included in source.

For a future compiled release, retain an approved review record tied to the exact package manifest, exact corresponding source and full notices. Review every changed dependency, binary, weight and asset on subsequent releases. The normal packaging script creates local builds and is not a publishing or compliance approval mechanism.
