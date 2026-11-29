#!/usr/bin/env python3
"""Apply one explicitly approved Cloud release to the root-managed Compose project."""

import argparse
from contextlib import closing
import fcntl
import hashlib
import json
import os
import re
import shutil
import signal
import subprocess
import tempfile
import time
from pathlib import Path
from urllib.error import HTTPError, URLError
from urllib.request import HTTPRedirectHandler, ProxyHandler, build_opener

HOME = Path("/etc/gamevault/deploy")
CONFIG = Path("/etc/gamevault")
DATA = Path("/var/lib/gamevault")
BACKUPS = Path("/var/backups/gamevault-cloud")
IMAGE = r"ghcr\.io/ryan-dgr/gamevault-cloud@sha256:[0-9a-f]{64}"
LEGACY = r"gamevault-cloud:legacy-[0-9a-f]{12}"
VERSION = r"cloud-v(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})"
ASSETS = {"cloud-windows.zip", "update-linux.py", "update-windows.ps1", "compose.yaml"}


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, *_args, **_kwargs):
        return None


def run(*command, env=None):
    return subprocess.run(command, check=True, env=env, stdout=subprocess.PIPE, text=True, timeout=300).stdout.strip()


def docker(*arguments, image=None):
    env = {key: value for key, value in os.environ.items()
           if key not in {"DOCKER_CONTEXT", "DOCKER_HOST", "COMPOSE_ENV_FILES"}}
    if image is not None:
        env["GAMEVAULT_CLOUD_IMAGE"] = image
    return run("docker", "--host", "unix:///var/run/docker.sock", *arguments, env=env)


def version(value):
    match = re.fullmatch(VERSION, value) if isinstance(value, str) else None
    if not match:
        raise ValueError("Select an exact stable version such as cloud-v1.0.0.")
    return tuple(map(int, match.groups()))


def unique_pairs(pairs):
    result = dict(pairs)
    if len(result) != len(pairs):
        raise ValueError("Duplicate release manifest field.")
    return result


def verified_manifest(directory, approved, certificate):
    version(approved)
    manifest = directory / "cloud-release.json"
    signature = directory / "cloud-release.json.sig"
    with manifest.open("rb") as source:
        body = source.read(8193)
    with signature.open("rb") as source:
        signed = source.read(1025)
    if not 0 < len(body) <= 8192 or not 0 < len(signed) <= 1024:
        raise ValueError("Invalid manifest or signature size.")
    # Verify the exact bytes that will be parsed, even if the download directory changes.
    with tempfile.TemporaryDirectory() as temporary:
        folder = Path(temporary)
        (folder / "manifest").write_bytes(body)
        (folder / "signature").write_bytes(signed)
        public = run("openssl", "x509", "-inform", "DER", "-in", str(certificate), "-pubkey", "-noout")
        (folder / "public").write_text(public + "\n", encoding="ascii")
        run("openssl", "dgst", "-sha256", "-verify", str(folder / "public"),
            "-sigopt", "rsa_padding_mode:pkcs1", "-signature", str(folder / "signature"), str(folder / "manifest"))
    doc = json.loads(body, object_pairs_hook=unique_pairs)
    if (not isinstance(doc, dict) or set(doc) != {"schema", "version", "commit", "image", "assets"} or
            type(doc["schema"]) is not int or doc["schema"] != 1 or doc["version"] != approved or
            not isinstance(doc["image"], str) or not re.fullmatch(IMAGE, doc["image"]) or
            not isinstance(doc["commit"], str) or not re.fullmatch(r"[0-9a-f]{40}", doc["commit"]) or
            not isinstance(doc["assets"], dict) or set(doc["assets"]) != ASSETS or
            any(not isinstance(digest, str) or not re.fullmatch(r"[0-9a-f]{64}", digest)
                for digest in doc["assets"].values())):
        raise ValueError("Manifest is incompatible with the approved Cloud release.")
    return doc


def read(name):
    path = HOME / name
    return json.loads(path.read_text()) if path.exists() else None


def persist(name, value):
    temporary = HOME / (name + ".new")
    with temporary.open("w") as stream:
        json.dump(value, stream)
        stream.flush()
        os.fsync(stream.fileno())
    temporary.replace(HOME / name)
    sync_directory(HOME)


def sync_directory(path):
    folder = os.open(path, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(folder)
    finally:
        os.close(folder)


def verify_image(image):
    if not (re.fullmatch(IMAGE, image) or re.fullmatch(LEGACY, image)):
        raise ValueError("Invalid recorded image reference.")


def compose(image, *arguments):
    verify_image(image)
    return docker("compose", "--project-name", "gamevault-cloud", "--env-file", "/dev/null",
                  "--file", str(HOME / "compose.yaml"), *arguments, image=image)


def image_is_running(image):
    service = compose(image, "ps", "-q", "gamevault-cloud")
    if not re.fullmatch(r"[0-9a-f]{12,64}", service):
        return False
    actual = docker("inspect", "--format", "{{.Image}} {{.State.Running}}", service)
    expected = docker("image", "inspect", "--format", "{{.Id}}", image)
    return actual == expected + " true"


def healthy(image):
    old = bool(re.fullmatch(LEGACY, image))
    path = "/v1/status" if old else "/health/ready"
    opener = build_opener(ProxyHandler({}), NoRedirect())
    deadline = time.monotonic() + 45
    while time.monotonic() < deadline:
        try:
            sockets = run("ss", "-H", "-ltn", "sport = :8787").splitlines()
            if (image_is_running(image) and len(sockets) == 1 and
                    sockets[0].split()[3] == "127.0.0.1:8787"):
                with opener.open("http://127.0.0.1:8787" + path, timeout=2) as response:
                    if not old and response.status == 200 and response.read(64) == b'{"ready":true}':
                        return
        except HTTPError as error:
            error.close()
            if old and error.code == 401:
                return
        except (URLError, OSError, subprocess.CalledProcessError):
            pass
        time.sleep(1)
    raise RuntimeError("Cloud did not become ready on the loopback listener.")


def backup():
    destination = Path(tempfile.mkdtemp(prefix="snapshot-", dir=BACKUPS))
    run("cp", "-a", "--", str(CONFIG / "cloud.json"), str(destination / "cloud.json"))
    run("cp", "-a", "--", str(DATA), str(destination / "data"))
    database = destination / "data/library.sqlite"
    if database.exists():
        import sqlite3
        with closing(sqlite3.connect(database.as_uri() + "?mode=ro", uri=True)) as connection:
            if connection.execute("PRAGMA quick_check").fetchall() != [("ok",)]:
                raise RuntimeError("The pre-update SQLite snapshot did not pass its integrity check.")
    run("sync", "-f", str(destination))
    return destination


def clear_transaction():
    (HOME / "transaction.json").unlink(missing_ok=True)
    sync_directory(HOME)


def restore_catalog(snapshot):
    if not re.fullmatch(r"snapshot-[a-z0-9_]{8}", snapshot):
        raise RuntimeError("Invalid catalog snapshot reference.")
    saved = BACKUPS / snapshot / "data"
    stage = Path(tempfile.mkdtemp(prefix=".gamevault-restore-", dir=DATA.parent))
    run("cp", "-a", "--", str(saved), str(stage / "data"))
    run("sync", "-f", str(stage))
    if DATA.exists():
        DATA.rename(stage / "former-data")
    (stage / "data").rename(DATA)
    sync_directory(DATA.parent)


def recover():
    transaction = read("transaction.json")
    if not transaction:
        return
    previous = transaction["old"]
    new = transaction["new"]
    if read("state.json") == transaction["committed"]:
        clear_transaction()
        return
    compose(new["image"], "stop", "gamevault-cloud")
    if transaction["backup"]:
        restore_catalog(transaction["backup"])
    compose(previous["image"], "up", "-d", "--no-build", "--pull", "never", "gamevault-cloud")
    healthy(previous["image"])
    clear_transaction()
    print("Previous Cloud image and pre-update data are active.")


def activate(state, candidate, highest, restore=None):
    previous = state["current"]
    compose(previous["image"], "config", "--quiet")
    if not image_is_running(previous["image"]):
        raise RuntimeError("The live project does not match the recorded current image.")
    committed = {"current": candidate, "previous": previous, "highest": highest}
    transaction = {"old": previous, "new": candidate, "backup": None, "committed": committed}
    persist("transaction.json", transaction)
    try:
        compose(previous["image"], "stop", "gamevault-cloud")
        transaction["backup"] = backup().name
        committed["previous_backup"] = transaction["backup"]
        persist("transaction.json", transaction)
        if restore:
            restore_catalog(restore)
        compose(candidate["image"], "up", "-d", "--no-build", "--pull", "never", "gamevault-cloud")
        healthy(candidate["image"])
        persist("state.json", committed)
        clear_transaction()
    except (Exception, KeyboardInterrupt):
        recover()
        raise
    print(f"Active Cloud image: {candidate['image']}. Backup: {transaction['backup']}.")


def adopt(local):
    if read("state.json") or read("transaction.json"):
        raise RuntimeError("This host already has updater state.")
    # Refuse a Portainer-owned project even if it was only stopped.
    existing = docker("ps", "-aq", "--filter", "label=com.docker.compose.project=gamevault-cloud")
    if existing:
        raise RuntimeError("Complete the Portainer ownership transfer before adoption.")
    image_id = docker("image", "inspect", "--format", "{{.Id}}", local)
    image = "gamevault-cloud:legacy-" + image_id.removeprefix("sha256:")[:12]
    verify_image(image)
    docker("tag", image_id, image)
    compose(image, "up", "-d", "--no-build", "--pull", "never", "gamevault-cloud")
    try:
        healthy(image)
    except (Exception, KeyboardInterrupt):
        compose(image, "down")
        raise
    persist("state.json", {"current": {"version": None, "image": image}, "previous": None, "highest": None})
    print("Existing local image adopted.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action", required=True)
    sub.add_parser("adopt").add_argument("local", choices=["gamevault-cloud:phase1", "gamevault-cloud:phase3"])
    upgrade = sub.add_parser("apply")
    upgrade.add_argument("approved")
    upgrade.add_argument("directory", type=Path)
    sub.add_parser("rollback").add_argument("--restore-data", action="store_true",
        help="Also restore the SQLite snapshot paired with the previous image.")
    sub.add_parser("recover")
    args = parser.parse_args()
    if os.geteuid() != 0:
        raise RuntimeError("Run on the Docker host as root after reviewing the selected version.")
    os.umask(0o077)
    for path in (HOME, BACKUPS):
        info = path.lstat()
        if not path.is_dir() or path.is_symlink() or info.st_uid != 0 or info.st_mode & 0o077:
            raise RuntimeError("Updater and backup directories must be private and owned by root.")
    for path in (HOME / "compose.yaml", CONFIG / "cloud.json"):
        info = path.lstat()
        if not path.is_file() or path.is_symlink() or info.st_uid != 0 or info.st_mode & 0o022:
            raise RuntimeError("Deployment configuration must be a protected root-owned file.")
    if DATA.is_symlink() or (DATA.exists() and not DATA.is_dir()):
        raise RuntimeError("The catalog mount must be a directory on the local host.")
    with (HOME / "lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        if args.action == "recover":
            recover()
            return
        if read("transaction.json"):
            raise RuntimeError("Run recover to complete the interrupted update first.")
        if args.action == "adopt":
            adopt(args.local)
            return
        state = read("state.json")
        if not state:
            raise RuntimeError("Adopt the existing deployment first.")
        if args.action == "rollback":
            if not state["previous"]:
                raise RuntimeError("No previous image is recorded.")
            snapshot = state.get("previous_backup") if args.restore_data else None
            if args.restore_data and not snapshot:
                raise RuntimeError("No snapshot is recorded for the previous image.")
            activate(state, state["previous"], state["highest"], restore=snapshot)
            return
        doc = verified_manifest(args.directory, args.approved, HOME / "cloud-release-signing.cer")
        if state["highest"] and version(doc["version"]) <= version(state["highest"]):
            raise RuntimeError("Forward updates must be newer than the highest installed version.")
        docker("pull", doc["image"])
        activate(state, {"version": doc["version"], "image": doc["image"]}, doc["version"])


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, lambda *_: signal.raise_signal(signal.SIGINT))
    try:
        main()
    except (RuntimeError, ValueError, OSError, subprocess.SubprocessError, KeyboardInterrupt) as error:
        raise SystemExit(f"Cloud update failed: {error}")
