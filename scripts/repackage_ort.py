#!/usr/bin/env python3
"""Rebuild the ONNX Runtime archives Murmur downloads, from Microsoft's NuGet
package, for publishing on Murmur's own `ort-v<version>` release.

Murmur used to fetch ONNX Runtime from microsoft/onnxruntime's GitHub releases,
which disappeared in November 2026. NuGet still carries the same binaries (the
win-x64 DLL is byte-identical to the old GitHub archive's), so this rebuilds
each archive with the old asset name and internal layout, which keeps
`runtime.rs`'s extraction unchanged:

    onnxruntime-<platform>-<version>/lib/<library>   plus LICENSE, ThirdPartyNotices.txt

Run with `uv run scripts/repackage_ort.py <version> <out-dir>`. It downloads
the package from nuget.org, refuses it unless the SHA512 matches the one
nuget.org publishes, writes the five archives deterministically (same input,
same bytes), and prints their SHA256s for the pins in
crates/murmur-core/src/stt/runtime.rs.
"""

import base64
import gzip
import hashlib
import io
import json
import struct
import sys
import tarfile
import urllib.request
import zipfile
from pathlib import Path

NUGET = "https://api.nuget.org/v3"
PACKAGE = "microsoft.ml.onnxruntime"
NOTICES = ("LICENSE", "ThirdPartyNotices.txt")
# Fixed timestamp so rebuilding yields byte-identical archives.
EPOCH = (1980, 1, 1, 0, 0, 0)

# Asset platform name -> (archive kind, NuGet runtime ids, library name).
TARGETS = {
    "win-x64": ("zip", ["win-x64"], "onnxruntime.dll"),
    "win-arm64": ("zip", ["win-arm64"], "onnxruntime.dll"),
    "osx-universal2": ("tgz", ["osx-x64", "osx-arm64"], "libonnxruntime.dylib"),
    "linux-x64": ("tgz", ["linux-x64"], "libonnxruntime.so"),
    "linux-aarch64": ("tgz", ["linux-arm64"], "libonnxruntime.so"),
}


def fetch(url: str) -> bytes:
    with urllib.request.urlopen(url, timeout=120) as response:
        return response.read()


def verified_package(version: str) -> zipfile.ZipFile:
    raw = fetch(f"{NUGET}/registration5-gz-semver2/{PACKAGE}/{version}.json")
    registration = json.loads(gzip.decompress(raw) if raw[:2] == b"\x1f\x8b" else raw)
    catalog = json.loads(fetch(registration["catalogEntry"]))
    if catalog["packageHashAlgorithm"] != "SHA512":
        sys.exit(f"unexpected hash algorithm {catalog['packageHashAlgorithm']}")
    package = fetch(f"{NUGET}-flatcontainer/{PACKAGE}/{version}/{PACKAGE}.{version}.nupkg")
    actual = base64.b64encode(hashlib.sha512(package).digest()).decode()
    if actual != catalog["packageHash"]:
        sys.exit(f"package SHA512 {actual} does not match nuget.org's {catalog['packageHash']}")
    return zipfile.ZipFile(io.BytesIO(package))


def universal_macho(slices: list[bytes]) -> bytes:
    """Join thin 64-bit Mach-O images into one fat (universal) image, as lipo does."""
    align = 14  # 16 KiB, the arm64 page size; valid for x86_64 too.
    header = struct.pack(">II", 0xCAFEBABE, len(slices))
    offset = (len(header) + 20 * len(slices) + (1 << align) - 1) & ~((1 << align) - 1)
    arches, body = b"", b""
    for image in slices:
        if image[:4] != b"\xcf\xfa\xed\xfe":
            sys.exit("expected a thin little-endian 64-bit Mach-O image")
        cputype, cpusubtype = struct.unpack_from("<iI", image, 4)
        arches += struct.pack(">iIIII", cputype, cpusubtype, offset, len(image), align)
        padding = offset - len(header) - 20 * len(slices) - len(body)
        body += b"\0" * padding + image
        offset = (offset + len(image) + (1 << align) - 1) & ~((1 << align) - 1)
    return header + arches + body


def write_zip(path: Path, files: dict[str, tuple[bytes, int]]) -> None:
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for name in sorted(files):
            data, mode = files[name]
            info = zipfile.ZipInfo(name, EPOCH)
            # Unix, whatever OS builds it, so the mode bits apply and the bytes match.
            info.create_system = 3
            info.external_attr = mode << 16
            info.compress_type = zipfile.ZIP_DEFLATED
            archive.writestr(info, data)


def write_tgz(path: Path, files: dict[str, tuple[bytes, int]]) -> None:
    with open(path, "wb") as out, gzip.GzipFile("", "wb", 9, out, mtime=0) as gz:
        with tarfile.open(fileobj=gz, mode="w", format=tarfile.PAX_FORMAT) as archive:
            for name in sorted(files):
                data, mode = files[name]
                info = tarfile.TarInfo(name)
                info.size, info.mode, info.mtime = len(data), mode, 0
                archive.addfile(info, io.BytesIO(data))


def main() -> int:
    if len(sys.argv) != 3:
        sys.exit("usage: repackage_ort.py <version> <out-dir>")
    version, out_dir = sys.argv[1], Path(sys.argv[2])
    out_dir.mkdir(parents=True, exist_ok=True)
    package = verified_package(version)
    notices = {name: (package.read(name), 0o644) for name in NOTICES}
    for platform, (kind, rids, library) in TARGETS.items():
        images = [package.read(f"runtimes/{rid}/native/{library}") for rid in rids]
        image = images[0] if len(images) == 1 else universal_macho(images)
        prefix = f"onnxruntime-{platform}-{version}"
        files = {f"{prefix}/{name}": data for name, data in notices.items()}
        files[f"{prefix}/lib/{library}"] = (image, 0o755)
        path = out_dir / f"{prefix}.{kind}"
        (write_zip if kind == "zip" else write_tgz)(path, files)
        print(f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
