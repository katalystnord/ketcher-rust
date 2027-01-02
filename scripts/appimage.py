#!/usr/bin/env python3
"""Pack target/release/ketcher and engine/ into an AppImage in target/.

Needs mksquashfs (squashfs-tools). The result runs on systems whose glibc is
at least as new as that of the machine the program was built on.
"""

import hashlib
import pathlib
import platform
import re
import shutil
import subprocess
import sys
import urllib.request

RUNTIME = "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64"
DIGEST = "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d"
ROOT = pathlib.Path(__file__).resolve().parent.parent
DESKTOP = """[Desktop Entry]
Type=Application
Name=Ketcher (Rust)
Comment=Draw chemical structures and reactions
Exec=ketcher %f
Icon=ketcher-rust
Terminal=false
Categories=Science;Chemistry;Education;
StartupWMClass=ketcher-rust
"""


def runtime():
    file = ROOT / "target/appimage-runtime"
    if not file.exists():
        with urllib.request.urlopen(RUNTIME, timeout=60) as reply:
            file.write_bytes(reply.read())
    data = file.read_bytes()
    if hashlib.sha256(data).hexdigest() != DIGEST:
        file.unlink()
        sys.exit("The AppImage runtime does not match the pinned hash.")
    return data


def main():
    if (platform.system(), platform.machine()) != ("Linux", "x86_64"):
        sys.exit("This makes AppImages for Linux on x86_64 only.")
    libraries = [ROOT / "engine" / f"lib{n}.so" for n in ("indigo", "indigo-inchi")]
    program = ROOT / "target/release/ketcher"
    for file in [program, *libraries]:
        if not file.is_file():
            sys.exit(f"{file} is missing; see README.md.")
    version = re.search(r'^version = "(.+)"', (ROOT / "Cargo.toml").read_text(), re.M)[1]
    head = runtime()

    tree = ROOT / "target/AppDir"
    shutil.rmtree(tree, ignore_errors=True)
    lib, doc = tree / "usr/lib/ketcher-rust", tree / "usr/share/doc/ketcher-rust"
    for folder in (tree / "usr/bin", lib, doc):
        folder.mkdir(parents=True)
    shutil.copy(program, tree / "usr/bin/ketcher")
    for file in libraries:
        shutil.copy(file, lib)
    for name in ("LICENSE", "NOTICE", "core/data/LICENSE-LiberationSans.txt",
                 "app/data/LICENSE-nazuchem.txt"):
        shutil.copy(ROOT / name, doc)
    shutil.copy(ROOT / "app/assets/icon.png", tree / "ketcher-rust.png")
    (tree / ".DirIcon").symlink_to("ketcher-rust.png")
    (tree / "ketcher-rust.desktop").write_text(DESKTOP)
    (tree / "AppRun").symlink_to("usr/bin/ketcher")

    image = ROOT / "target/appimage.squashfs"
    image.unlink(missing_ok=True)
    subprocess.run(["mksquashfs", tree, image, "-root-owned", "-noappend", "-quiet",
                    "-no-progress", "-comp", "zstd"], check=True)
    out = ROOT / f"target/Ketcher-Rust-{version}-x86_64.AppImage"
    out.unlink(missing_ok=True)
    out.write_bytes(head + image.read_bytes())
    out.chmod(0o755)
    image.unlink()
    print(out)


if __name__ == "__main__":
    main()
