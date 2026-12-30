"""Stage pinned Windows companions. Only the operator can start setup on the goggles."""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import zipfile

PC = "https://github.com/tinkerglass-org/tinkerglass-mod-pcdisplay/releases/download/v0.8.0/"
ARCHIVES = {
    "platform.zip": ("https://dl.google.com/android/repository/platform-tools-latest-windows.zip",
                     "89d108360a3bf2924d3bea837239edaccc22fd6ff5befd3787c4348a9fe4f09d"),
    "pcdisplay-win32-x64.tar.gz": (PC + "pcdisplay-win32-x64.tar.gz",
                                   "591fcad8fd1ac6bfeed29caefa2baa7f4ebdfca394fadbc9ae4116b9f11e4940"),
    "tinkerglass-mod.zip": (PC + "tinkerglass-mod.zip",
                            "5f29fceb3444e2ca51b00e0c2b9a4ce7b8e87b925065bf158a07b76481684f85"),
}


def archive(name, cache):
    url, digest = ARCHIVES[name]
    path = cache / name
    if not path.exists():
        tmp = path.with_suffix(".part")
        subprocess.run(["curl.exe" if os.name == "nt" else "curl", "-q", "-fsSL",
                        "--proto", "=https", "--retry", "3", "--max-time", "300",
                        "-o", str(tmp), url], check=True)
        if hashlib.sha256(tmp.read_bytes()).hexdigest() != digest:
            tmp.unlink()
            raise ValueError(f"Unexpected upstream build: {name}")
        tmp.replace(path)
    if hashlib.sha256(path.read_bytes()).hexdigest() != digest:
        raise ValueError(f"Invalid cached file: {name}")
    return path


def package(dest, cache):
    cache.mkdir(parents=True, exist_ok=True)
    pc = dest / "Eyepiece"
    pc.mkdir(parents=True)
    with zipfile.ZipFile(archive("platform.zip", cache)) as sdk:
        for name in ("adb.exe", "AdbWinApi.dll", "AdbWinUsbApi.dll", "NOTICE.txt", "source.properties"):
            sdk.extract("platform-tools/" + name, dest)
    with tarfile.open(archive("pcdisplay-win32-x64.tar.gz", cache)) as files:
        for entry in files:
            if entry.isdir():
                continue
            if not entry.isfile() or not (pc / entry.name).resolve().is_relative_to(pc.resolve()):
                raise ValueError(entry.name)
            target = pc / entry.name
            target.parent.mkdir(parents=True, exist_ok=True)
            with files.extractfile(entry) as src, target.open("xb") as out:
                shutil.copyfileobj(src, out)
    receiver = archive("tinkerglass-mod.zip", cache)
    shutil.copyfile(receiver, pc / receiver.name)
    with zipfile.ZipFile(receiver) as mod:
        for name in ("NOTICE", "THIRD-PARTY-NOTICES"):
            (pc / name).write_bytes(mod.read("files/mods/pcdisplay/assets/" + name))
    if not (pc / "pcdisplay.exe").is_file() or not (pc / "web/index.html").is_file():
        raise ValueError("Missing PC Display files")


if __name__ == "__main__":
    package(Path(sys.argv[1]), Path(sys.argv[2]))
