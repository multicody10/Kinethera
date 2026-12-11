"""Exercise the actual streaming release writer without network access."""
import concurrent.futures
import hashlib
import io
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import zipfile

os.environ.setdefault("GITHUB_REPOSITORY", "test/kinethera")
import portable_release as release


class PortableArchiveTests(unittest.TestCase):
    def test_old_timestamp_and_split_round_trip(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            package = root / "Kinethera"
            package.mkdir()
            parts = root / "parts"
            parts.mkdir()
            old = package / "LICENSE"
            old.write_bytes(b"License text\n")
            os.utime(old, (86400, 86400))
            weights = package / "model.gguf"
            weights.write_bytes(bytes(range(256)) * 16)
            captured = {}

            def fake_upload(tag, path):
                captured[path.name] = path.read_bytes()
                path.unlink()

            with patch.object(release, "PART_BYTES", 1024), \
                 patch.object(release, "upload", fake_upload), \
                 concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
                output = release.SplitZip(parts, "test.zip", "test", pool)
                try:
                    release.write_package(output, package)
                    manifest = output.finish()
                finally:
                    output.abort()

            self.assertGreater(len(manifest["parts"]), 1)
            chunks = []
            for part in manifest["parts"]:
                payload = captured[part["name"]]
                self.assertEqual(len(payload), part["bytes"])
                self.assertEqual(hashlib.sha256(payload).hexdigest(), part["sha256"])
                self.assertLessEqual(len(payload), 1024)
                chunks.append(payload)
            combined = b"".join(chunks)
            self.assertEqual(len(combined), manifest["bytes"])
            self.assertEqual(hashlib.sha256(combined).hexdigest(), manifest["sha256"])
            with zipfile.ZipFile(io.BytesIO(combined)) as archive:
                self.assertIsNone(archive.testzip())
                self.assertEqual(archive.read("Kinethera/LICENSE"), old.read_bytes())
                self.assertEqual(archive.getinfo("Kinethera/LICENSE").date_time[:3], (1980, 1, 1))
                self.assertEqual(archive.read("Kinethera/model.gguf"), weights.read_bytes())
                self.assertEqual(archive.getinfo("Kinethera/model.gguf").compress_type, zipfile.ZIP_STORED)


if __name__ == "__main__":
    unittest.main()
