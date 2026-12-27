#!/usr/bin/env python3
"""Put EPAM's Indigo library in engine/, where the program looks for it.

Takes the build for this machine from the epam.indigo package on PyPI and
checks it against the hash pinned here.
"""

import hashlib
import io
import pathlib
import platform
import sys
import urllib.request
import zipfile

VERSION = "1.51.0rc1"  # The version Ketcher 3.23.0-rc.1 is built with.
BASE = "https://files.pythonhosted.org/packages/"
BUILDS = {
    ("Linux", "x86_64"): (
        "d3/8c/03ae254b0796aa4460532a00e15b9df97b1923622417fc14ce168eb22981/",
        "manylinux1_x86_64",
        "fbca9e386822b03f9f8781902e1be46306143e49e4530492b06979bbfd6f8bec",
    ),
    ("Linux", "aarch64"): (
        "ed/67/2084e447ac07c7e4df9cf753df8951c066b1756e9ecce4f1a4fe125859d0/",
        "manylinux2014_aarch64",
        "22fe47779011628bf71794bb36809e2c611d8e83c4d19ef7de0701007d443288",
    ),
    ("Darwin", "arm64"): (
        "52/ae/8be5d3faf77170843c34937833b699ca90d2118aff5b0b8f0d350c614132/",
        "macosx_11_0_arm64",
        "0b399a60d769d8e930ee99e0401aac98bcd1eeec8fbe3f851a8f167df3ca5095",
    ),
    ("Darwin", "x86_64"): (
        "34/2c/ca5815df69be25dea0f9a79d2c507f1ea178737b61782ddbb80dcf7a9d22/",
        "macosx_11_0_x86_64",
        "57dfb9f3353e29f646b02a04e13e60c36868c4cc0c8c6a7c9a8fc88fcb3db842",
    ),
    ("Windows", "AMD64"): (
        "5f/04/ada90337a8db50e5610041176f791e9bf43b3d86fce07db697af560f2464/",
        "win_amd64",
        "4626a48d600cb7992828093b3d9c9b57fed3c608f46bef697b8acceb24b8d3dd",
    ),
}
WANTED = ("indigo.", "libindigo.", "indigo-inchi.", "libindigo-inchi.", "vcruntime", "msvcp")


def main():
    here = (platform.system(), platform.machine())
    if here not in BUILDS:
        sys.exit(f"No Indigo build is known for {here[0]} on {here[1]}.")
    folder, tag, digest = BUILDS[here]
    url = f"{BASE}{folder}epam_indigo-{VERSION}-py3-none-{tag}.whl"
    out = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else
                       pathlib.Path(__file__).resolve().parent.parent / "engine")
    with urllib.request.urlopen(url, timeout=60) as reply:
        data = reply.read()
    if hashlib.sha256(data).hexdigest() != digest:
        sys.exit("The download does not match the pinned hash; nothing was written.")
    out.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(io.BytesIO(data)) as wheel:
        for name in wheel.namelist():
            leaf = name.rsplit("/", 1)[-1]
            if "/lib/" in f"/{name}" and leaf.lower().startswith(WANTED):
                (out / leaf).write_bytes(wheel.read(name))
                print(out / leaf)


if __name__ == "__main__":
    main()
