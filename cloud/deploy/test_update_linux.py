"""Exercise the signed release contract and durable rollback without a Docker daemon."""

import importlib.util
from contextlib import closing
import json
import sqlite3
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("updater", Path(__file__).with_name("update-linux.py"))
updater = importlib.util.module_from_spec(spec)
spec.loader.exec_module(updater)


class DeploymentTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.signing = tempfile.TemporaryDirectory()
        cls.addClassCleanup(cls.signing.cleanup)
        folder = Path(cls.signing.name)
        cls.key, cls.cert = folder / "key.pem", folder / "cert.cer"
        subprocess.run([
            "openssl", "req", "-x509", "-newkey", "rsa:3072", "-nodes", "-days", "1",
            "-subj", "/CN=Disposable Cloud test", "-outform", "DER",
            "-keyout", str(cls.key), "-out", str(cls.cert),
        ], check=True, capture_output=True)

    def sign(self, folder, contents):
        manifest = folder / "cloud-release.json"
        manifest.write_text(contents, encoding="utf-8")
        subprocess.run(["openssl", "dgst", "-sha256", "-sign", str(self.key), "-out",
                        str(folder / "cloud-release.json.sig"), str(manifest)], check=True)
        return manifest

    def test_release_requires_exact_version_signature_and_fixed_repository(self):
        doc = {
            "schema": 1, "version": "cloud-v1.2.3", "commit": "f" * 40,
            "image": "ghcr.io/ryan-dgr/gamevault-cloud@sha256:" + "a" * 64,
            "assets": {name: "0" * 64 for name in updater.ASSETS},
        }
        with tempfile.TemporaryDirectory() as directory:
            folder = Path(directory)
            manifest = self.sign(folder, json.dumps(doc))
            self.assertEqual(updater.verified_manifest(folder, doc["version"], self.cert), doc)
            with self.assertRaises(ValueError):
                updater.verified_manifest(folder, "cloud-v1.2.4", self.cert)
            manifest.write_text(json.dumps({**doc, "commit": "e" * 40}))
            with self.assertRaises(subprocess.CalledProcessError):
                updater.verified_manifest(folder, doc["version"], self.cert)
            self.sign(folder, json.dumps({**doc, "image": "ghcr.io/somebody-else/gamevault-cloud:latest"}))
            with self.assertRaises(ValueError):
                updater.verified_manifest(folder, doc["version"], self.cert)
            self.sign(folder, '{"schema":1,' + json.dumps(doc)[1:])
            with self.assertRaises(ValueError):
                updater.verified_manifest(folder, doc["version"], self.cert)

    def test_failed_health_restores_original_database_and_local_image(self):
        with tempfile.TemporaryDirectory() as directory:
            temporary = Path(directory)
            home, config, data, archives = (temporary / name for name in ("deploy", "config", "data", "backups"))
            for folder in (home, config, data, archives):
                folder.mkdir()
            (config / "cloud.json").write_text('{"fixture":true}')
            with closing(sqlite3.connect(data / "library.sqlite")) as database:
                database.execute("CREATE TABLE fixture (value integer)")
                database.execute("INSERT INTO fixture VALUES (42)")
                database.commit()
            old = {"version": None, "image": "gamevault-cloud:legacy-" + "0" * 12}
            new = {"version": "cloud-v1.2.3", "image": "ghcr.io/ryan-dgr/gamevault-cloud@sha256:" + "a" * 64}
            state = {"highest": None, "current": old, "previous": None}

            def check(image):
                if image == new["image"]:
                    (data / "library.sqlite").write_bytes(b"failed candidate")
                    raise RuntimeError("unhealthy candidate")

            def local_only(*arguments, **kwargs):
                if arguments[0] != "docker":
                    return subprocess.run(arguments, check=True, capture_output=True, text=True, **kwargs).stdout
                return ""

            with (
                patch.multiple(updater, HOME=home, CONFIG=config, DATA=data, BACKUPS=archives),
                patch.object(updater, "compose") as compose,
                patch.object(updater, "image_is_running", return_value=True),
                patch.object(updater, "healthy", side_effect=check),
                patch.object(updater, "run", side_effect=local_only),
            ):
                updater.persist("state.json", state)
                with self.assertRaisesRegex(RuntimeError, "unhealthy candidate"):
                    updater.activate(state, new, new["version"])
                self.assertEqual(updater.read("state.json"), state)
                self.assertIsNone(updater.read("transaction.json"))
                compose.assert_any_call(old["image"], "up", "-d", "--no-build", "--pull", "never", "gamevault-cloud")
                with closing(sqlite3.connect(data / "library.sqlite")) as database:
                    self.assertEqual(database.execute("SELECT value FROM fixture").fetchone(), (42,))
                archive = next(archives.iterdir())
                self.assertEqual((archive / "cloud.json").read_text(), (config / "cloud.json").read_text())
                with patch.object(updater, "healthy"):
                    updater.activate(state, new, new["version"])
                    forward = updater.read("state.json")
                    with closing(sqlite3.connect(data / "library.sqlite")) as database:
                        database.execute("UPDATE fixture SET value = 43")
                        database.commit()
                    updater.activate(forward, old, forward["highest"], restore=forward["previous_backup"])
                rolled_back = updater.read("state.json")
                self.assertEqual(rolled_back["highest"], new["version"])
                with closing(sqlite3.connect(data / "library.sqlite")) as database:
                    self.assertEqual(database.execute("SELECT value FROM fixture").fetchone(), (42,))
                saved = archives / rolled_back["previous_backup"] / "data/library.sqlite"
                with closing(sqlite3.connect(saved)) as database:
                    self.assertEqual(database.execute("SELECT value FROM fixture").fetchone(), (43,))


if __name__ == "__main__":
    unittest.main()
