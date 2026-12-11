"""Stream a ZIP64 package into bounded, concurrently uploaded release assets."""
import collections
import concurrent.futures
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time
import tomllib
import zipfile

PART_BYTES = 1024 * 1024 * 1024
REPO = os.environ["GITHUB_REPOSITORY"]


def gh(*args):
    subprocess.run(["gh", *args, "--repo", REPO], check=True, timeout=1800)


def upload(tag, path):
    for attempt in range(3):
        try:
            gh("release", "upload", tag, str(path), "--clobber")
            path.unlink()
            return
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired):
            if attempt == 2:
                raise
            time.sleep(2 ** (attempt + 1))


class SplitZip:
    """Nonseekable output with one upload overlapping the next part's creation."""

    def __init__(self, directory, name, tag, pool):
        self.directory, self.name, self.tag, self.pool = directory, name, tag, pool
        self.pending = collections.deque()
        self.parts = []
        self.offset = self.size = 0
        self.total_hash = hashlib.sha256()
        self.file = None

    def tell(self):
        return self.offset

    def flush(self):
        if self.file:
            self.file.flush()

    def _open(self):
        self.path = self.directory / f"{self.name}.{len(self.parts) + 1:03d}"
        self.file = self.path.open("wb")
        self.part_hash = hashlib.sha256()
        self.size = 0

    def _finish_part(self):
        self.file.close()
        self.file = None
        self.parts.append({"name": self.path.name, "bytes": self.size,
                           "sha256": self.part_hash.hexdigest()})
        print(f"Uploading {self.path.name} ({self.size:,} bytes)", flush=True)
        self.pending.append(self.pool.submit(upload, self.tag, self.path))
        # At most two part files occupy disk, even if uploads are slower.
        if len(self.pending) >= 2:
            self.pending.popleft().result()

    def write(self, data):
        view = memoryview(data)
        self.total_hash.update(view)
        while view:
            if self.file is None:
                self._open()
            count = min(len(view), PART_BYTES - self.size)
            chunk = view[:count]
            self.file.write(chunk)
            self.part_hash.update(chunk)
            self.size += count
            self.offset += count
            view = view[count:]
            if self.size == PART_BYTES:
                self._finish_part()
        return len(data)

    def finish(self):
        if self.file is not None:
            self._finish_part()
        while self.pending:
            self.pending.popleft().result()
        return {"archive": self.name, "bytes": self.offset,
                "sha256": self.total_hash.hexdigest(), "parts": self.parts}

    def abort(self):
        if self.file is not None:
            self.file.close()
            self.file = None


def main():
    package = Path("dist/Kinethera")
    if not (package / "Kinethera.exe").is_file():
        raise RuntimeError("Verified package is missing")
    evidence = Path("validation/release-audit/package-artifacts.csv")
    if not evidence.is_file() or not (package / "licenses/windows-crate-licenses.csv").is_file():
        raise RuntimeError("Redistribution evidence is missing")
    version = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    tag = f"v{version}-portable.{os.environ['GITHUB_RUN_NUMBER']}.{os.environ['GITHUB_RUN_ATTEMPT']}"
    name = f"Kinethera-{version}-windows-x64.zip"
    notes = (
        "Private draft for local testing. Not cleared for public redistribution.\n\n"
        "Download every numbered ZIP part, SHA256.json and Extract-Kinethera.ps1 "
        "into one directory. Run the extraction script to verify every part and "
        "extract the portable Kinethera folder. Open Kinethera.exe from that folder. "
        "The core runtime and default model weights are included; optional quality "
        "engines and higher precision models are not. Windows x64 and compatible "
        "NVIDIA drivers are required for CUDA inference. GPU inference was not tested in CI.\n\n"
        "The exact corresponding source is attached separately. See the included "
        "redistribution audit before publishing or sharing this draft. The exact file "
        "inventory and collected Rust crate notices accompany this build.\n"
    )
    with tempfile.TemporaryDirectory(dir=package.parent) as temporary:
        root = Path(temporary)
        note_path = root / "notes.md"
        note_path.write_text(notes, encoding="utf-8")
        gh("release", "create", tag, "--draft", "--title", f"Kinethera {version} Portable",
           "--target", os.environ["GITHUB_SHA"], "--notes-file", str(note_path))
        try:
            with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
                output = SplitZip(root, name, tag, pool)
                try:
                    with zipfile.ZipFile(output, "w", allowZip64=True,
                                         compression=zipfile.ZIP_DEFLATED, compresslevel=1) as archive:
                        for path in sorted(package.rglob("*")):
                            if not path.is_file():
                                continue
                            relative = path.relative_to(package.parent).as_posix()
                            print(f"Archiving {relative}", flush=True)
                            method = (zipfile.ZIP_STORED if path.suffix.lower() in
                                      {".gguf", ".safetensors", ".onnx", ".zip", ".mp4"}
                                      else zipfile.ZIP_DEFLATED)
                            archive.write(path, relative, compress_type=method, compresslevel=1)
                    manifest = output.finish()
                finally:
                    output.abort()
                manifest_path = root / "SHA256.json"
                manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
                source = root / "Kinethera-source.zip"
                subprocess.run(["git", "archive", "--format=zip", f"--output={source}",
                                os.environ["GITHUB_SHA"]], check=True)
                extractor = root / "Extract-Kinethera.ps1"
                extractor.write_bytes(Path(".github/scripts/extract-portable.ps1").read_bytes())
                inventory = root / "package-artifacts.csv"
                inventory.write_bytes(evidence.read_bytes())
                for future in [pool.submit(upload, tag, p) for p in (manifest_path, source, extractor, inventory)]:
                    future.result()
        except BaseException:
            try:
                gh("release", "delete", tag, "--yes")
            except Exception as error:
                print(f"Could not remove incomplete draft {tag}: {error}", flush=True)
            raise
    url = f"https://github.com/{REPO}/releases/tag/{tag}"
    print(f"Private draft ready: {url}", flush=True)
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as summary:
        summary.write(f"### Portable build complete\n\n[Open private draft release]({url})\n\n"
                      f"{len(manifest['parts'])} ZIP parts; {manifest['bytes']:,} bytes total.\n"
                      "CPU smoke test passed. GPU inference and redistribution approval remain outstanding.\n")


if __name__ == "__main__":
    main()
