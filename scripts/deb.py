#!/usr/bin/env python3
"""Build Ketcher and pack it and engine/ into a .deb in target/.

    python3 scripts/deb.py [PROGRAM]

Needs dpkg-deb and objdump (binutils). The package asks for the glibc that the
program was built with, so build it on the oldest system it has to run on.
"""

import gzip
import hashlib
import pathlib
import re
import shutil
import subprocess
import sys
import time

from appimage import DESKTOP, ROOT

# The program loads most of these while it runs, so dpkg-shlibdeps would not
# find them.
LIBRARIES = """libgcc-s1 libdbus-1-3 libegl1 libgl1 libwayland-client0
libwayland-egl1 libx11-6 libx11-xcb1 libxcb1 libxcursor1 libxi6
libxkbcommon0 libxkbcommon-x11-0 libxrender1""".split()

CONTROL = """Package: ketcher-rust
Version: {version}
Section: science
Priority: optional
Architecture: amd64
Maintainer: Katalyst Nord <katalystnord@users.noreply.github.com>
Homepage: https://github.com/katalystnord/ketcher-rust
Installed-Size: {size}
Depends: libc6 (>= {glibc}), {libraries}
Recommends: xdg-desktop-portal | zenity
Description: chemical structure editor
 Draws molecules, reactions, polymers and macromolecules, and works offline.
 It is a port to Rust of Ketcher, the structure editor by EPAM Systems, and
 includes EPAM's Indigo library for layout, checks and file formats.
 .
 Files can be opened and saved as KET, MOL, RXN, SMILES, InChI, CDXML and more.
"""

COPYRIGHT = """Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: Ketcher in Rust
Source: https://github.com/katalystnord/ketcher-rust
Comment: What comes from others is in the file NOTICE beside this one.

Files: *
Copyright: 2026 Katalyst Nord
           2018 EPAM Systems
License: Apache-2.0

Files: usr/bin/ketcher-rust
Copyright: 2010 Google Corporation
           2012 Red Hat, Inc.
License: OFL-1.1
Comment: For the Liberation Sans fonts in it. The text of the license is in
 LICENSE-LiberationSans.txt beside this file.

License: Apache-2.0
 On Debian systems the text is in /usr/share/common-licenses/Apache-2.0.

License: OFL-1.1
 See LICENSE-LiberationSans.txt.
"""


def glibc(files):
    """The newest version of glibc that these files ask for."""
    found = set()
    for file in files:
        table = subprocess.run(["objdump", "-T", file], check=True, capture_output=True, text=True)
        found |= {tuple(map(int, v.split("."))) for v in re.findall(r"GLIBC_([\d.]+)", table.stdout)}
    return ".".join(map(str, max(found)))


def main():
    if len(sys.argv) > 1:
        program = pathlib.Path(sys.argv[1])
    else:
        # Or else an old program would go into the package unnoticed.
        subprocess.run(["cargo", "build", "--release", "-p", "ketcher"], cwd=ROOT, check=True)
        program = ROOT / "target/release/ketcher"
    engine = [ROOT / "engine" / f"lib{n}.so" for n in ("indigo", "indigo-inchi")]
    for file in [program, *engine]:
        if not file.is_file():
            sys.exit(f"{file} is missing; see README.md.")
    version = re.search(r'^version = "(.+)"', (ROOT / "Cargo.toml").read_text(), re.M)[1]

    tree = ROOT / "target/deb"
    shutil.rmtree(tree, ignore_errors=True)

    def put(path, content, mode=0o644):
        file = tree / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_bytes(content if isinstance(content, bytes) else content.encode())
        file.chmod(mode)

    put("usr/bin/ketcher-rust", program.read_bytes(), 0o755)
    for file in engine:
        put(f"usr/lib/ketcher-rust/{file.name}", file.read_bytes())
    put("usr/share/applications/ketcher-rust.desktop",
        DESKTOP.replace("Exec=ketcher ", "Exec=ketcher-rust "))
    put("usr/share/icons/hicolor/256x256/apps/ketcher-rust.png",
        (ROOT / "app/assets/icon.png").read_bytes())
    doc = "usr/share/doc/ketcher-rust"
    put(f"{doc}/copyright", COPYRIGHT)
    for name in ("NOTICE", "core/data/LICENSE-LiberationSans.txt",
                 "app/data/LICENSE-nazuchem.txt"):
        put(f"{doc}/{pathlib.Path(name).name}", (ROOT / name).read_bytes())
    date = time.strftime("%a, %d %b %Y %H:%M:%S +0000", time.gmtime())
    put(f"{doc}/changelog.gz", gzip.compress(
        f"ketcher-rust ({version}) stable; urgency=medium\n\n"
        f"  * See https://github.com/katalystnord/ketcher-rust/releases/tag/v{version}\n\n"
        f" -- Katalyst Nord <katalystnord@users.noreply.github.com>  {date}\n".encode()))

    files = sorted(f for f in tree.rglob("*") if f.is_file())
    sums = [f"{hashlib.md5(f.read_bytes()).hexdigest()}  {f.relative_to(tree)}\n" for f in files]
    put("DEBIAN/control", CONTROL.format(
        version=version, glibc=glibc([program, *engine]), libraries=", ".join(LIBRARIES),
        size=sum(f.stat().st_size for f in files) // 1024))
    put("DEBIAN/md5sums", "".join(sums))
    for folder in [tree, *(d for d in tree.rglob("*") if d.is_dir())]:
        folder.chmod(0o755)

    out = ROOT / f"target/ketcher-rust_{version}_amd64.deb"
    subprocess.run(["dpkg-deb", "--root-owner-group", "-Zxz", "--build", tree, out],
                   check=True, stdout=subprocess.DEVNULL)
    print(out)


if __name__ == "__main__":
    main()
