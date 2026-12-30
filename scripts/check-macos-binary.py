"""Check a macOS binary that was built on Linux, where it can't be run.

Confirms the CPU type, the oldest macOS it supports, that it needs only libraries that
ship with macOS, and, for Apple Silicon, that it is signed (unsigned ones won't start).

Usage: python3 scripts/check-macos-binary.py <binary> <x86_64|aarch64> <max minimum macOS>
"""

import struct
import sys

CPU = {0x01000007: "x86_64", 0x0100000C: "aarch64"}
LC_LOAD_DYLIB, LC_CODE_SIGNATURE, LC_VERSION_MIN, LC_BUILD_VERSION = 0xC, 0x1D, 0x24, 0x32


def version(raw: int) -> tuple[int, int]:
    return raw >> 16, raw >> 8 & 0xFF


def main() -> None:
    path, arch, limit = sys.argv[1:]
    with open(path, "rb") as f:
        data = f.read()
    magic, cpu = struct.unpack_from("<II", data)
    if magic != 0xFEEDFACF:
        sys.exit(f"{path}: not a 64-bit macOS binary")

    minimum, signed, libraries = None, False, []
    offset = 32
    for _ in range(struct.unpack_from("<I", data, 16)[0]):
        command, size = struct.unpack_from("<II", data, offset)
        if command == LC_BUILD_VERSION:
            minimum = version(struct.unpack_from("<I", data, offset + 12)[0])
        elif command == LC_VERSION_MIN:
            minimum = version(struct.unpack_from("<I", data, offset + 8)[0])
        elif command == LC_CODE_SIGNATURE:
            signed = True
        elif command == LC_LOAD_DYLIB:
            name = data[offset + 24 : offset + size].split(b"\0")[0].decode()
            libraries.append(name)
        offset += size

    print(f"{path}: {CPU.get(cpu, cpu)}, macOS {minimum}, signed={signed}, {libraries}")
    problems = []
    if CPU.get(cpu) != arch:
        problems.append(f"expected {arch}")
    if minimum is None or minimum > tuple(int(n) for n in limit.split(".")):
        problems.append(f"needs a newer macOS than {limit}")
    if arch == "aarch64" and not signed:
        problems.append("not signed, so it won't start on Apple Silicon")
    if extra := [x for x in libraries if not x.startswith(("/usr/lib/", "/System/"))]:
        problems.append(f"needs libraries that don't ship with macOS: {extra}")
    if problems:
        sys.exit("error: " + "; ".join(problems))


if __name__ == "__main__":
    main()
