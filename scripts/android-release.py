#!/usr/bin/env python3
"""Helpers for the signed Android release (#42). Tested by scripts/android-release-test.py.

  version [--from X.Y.Z]            print "<versionName> <versionCode>" for Cargo.toml's version (or the given one).
                                    android/app/build.gradle.kts asks this, so there is one formula
  certificate [FILE]                print "unset" when android/signing-certificate.txt says "not set yet", or the
                                    fingerprint (64 lower case hex) when it has one. A file that is neither fails (exit 1),
                                    so a typo can never turn into a release without an APK
  build-tools                       print the newest release build-tools folder of the Android SDK (a preview such as
                                    36.1.0-rc1 is skipped)
  check APK [options]               check a built APK: package id, version, not debuggable, 16 KB pages, signature.
                                    Unless --skip-signature is given, --fingerprint is required: an APK signed with
                                    some other key must never pass
      --package ID                  the id it must have (default nl.itsrene.tune)
      --version X.Y.Z               the version it must have (default: Cargo.toml's)
      --fingerprint HEX|FILE        the certificate it must be signed with; FILE is the signing-certificate.txt format
      --skip-signature              the APK is not signed yet: leave out the signature checks (and the fingerprint)
      --build-tools DIR             where aapt2 and apksigner are (default: the newest in $ANDROID_HOME/build-tools)

Exit codes: 0 fine, 1 a real problem (every problem is printed), 2 wrong use.
"""
import os
import re
import struct
import subprocess
import sys
import zipfile

here = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(here)
CARGO_TOML = os.path.join(ROOT, "Cargo.toml")
CERTIFICATE_FILE = os.path.join(ROOT, "android", "signing-certificate.txt")
PACKAGE = "nl.itsrene.tune"
PAGE = 16384
# the 16 KB rule is for 64 bit libraries; the 32 bit ones keep the old 4 KB pages
SIXTY_FOUR_BIT = ("arm64-v8a", "x86_64")


class Problem(Exception):
    pass


# ---- the version -------------------------------------------------------------------------------------------------

def cargo_version(path=CARGO_TOML):
    with open(path) as f:
        for line in f:
            m = re.match(r'version\s*=\s*"([^"]+)"', line)
            if m:
                return m.group(1)
    raise Problem(f"No version found in {path}.")


def version_code(version):
    """major * 1,000,000 + minor * 1,000 + patch: rises with every version, and fits Android's limit of 2,100,000,000."""
    m = re.fullmatch(r"(\d+)\.(\d+)\.(\d+)", version)
    if not m:
        raise Problem(f"The version {version!r} is not X.Y.Z. A release APK needs a plain version, without a suffix such as -rc.1.")
    major, minor, patch = (int(g) for g in m.groups())
    if minor > 999 or patch > 999 or major > 2000:
        raise Problem(f"The version {version} is too big for the version code (minor and patch up to 999, major up to 2000).")
    code = major * 1_000_000 + minor * 1_000 + patch
    if code < 1:
        raise Problem(f"The version {version} gives version code 0, which Android does not take. Start at 0.0.1 or higher.")
    return code


# ---- the certificate file ----------------------------------------------------------------------------------------

def read_certificate(text):
    """None for "not set yet", else the fingerprint as 64 lower case hex."""
    lines = [l.strip() for l in text.splitlines()]
    lines = [l for l in lines if l and not l.startswith("#")]
    if len(lines) != 1:
        raise Problem("The certificate file must have exactly one line besides comments: 'not set yet' or the SHA-256 fingerprint.")
    line = lines[0]
    if re.fullmatch(r"not set yet", line, re.I):
        return None
    hexed = re.sub(r"[:\s]", "", line).lower()
    if not re.fullmatch(r"[0-9a-f]{64}", hexed):
        raise Problem(f"The certificate file says {line!r}. It must say 'not set yet' or a SHA-256 fingerprint (64 hex digits, colons allowed).")
    return hexed


# ---- reading an APK ----------------------------------------------------------------------------------------------

def parse_badging(text):
    """What `aapt2 dump badging` says: the id, the version and whether the app is debuggable."""
    m = re.search(r"^package: name='([^']*)' versionCode='([^']*)' versionName='([^']*)'", text, re.M)
    if not m:
        raise Problem("aapt2 did not print a package line. Is this an APK?")
    return {
        "package": m.group(1),
        "code": m.group(2),
        "name": m.group(3),
        "debuggable": re.search(r"^application-debuggable\b", text, re.M) is not None,
    }


def elf_problem(data, where):
    """None when the library's loadable segments are aligned to 16 KB, else what is wrong."""
    if data[:4] != b"\x7fELF":
        return f"{where}: not an ELF file"
    bits, order = data[4], data[5]
    if order != 1:
        return f"{where}: not little endian"
    try:
        if bits == 2:
            phoff, = struct.unpack_from("<Q", data, 0x20)
            size, count = struct.unpack_from("<HH", data, 0x36)
            align_at, kind = 48, "<Q"
        elif bits == 1:
            phoff, = struct.unpack_from("<I", data, 0x1C)
            size, count = struct.unpack_from("<HH", data, 0x2A)
            align_at, kind = 28, "<I"
        else:
            return f"{where}: unknown ELF class {bits}"
        loads = []
        for i in range(count):
            at = phoff + i * size
            kind_of, = struct.unpack_from("<I", data, at)
            if kind_of == 1:
                loads.append(struct.unpack_from(kind, data, at + align_at)[0])
    except struct.error:
        return f"{where}: the program headers are cut off"
    if not loads:
        return f"{where}: no loadable segment"
    worst = min(loads)
    if worst < PAGE:
        return f"{where}: a segment is aligned to {worst} bytes, it needs {PAGE} (16 KB). Link with -Wl,-z,max-page-size=16384 or use NDK r28 or newer"
    return None


def native_problems(apk):
    """Problems with the native libraries of an APK: 16 KB ELF alignment, stored (not compressed) and 16 KB aligned in the zip."""
    problems = []
    seen = {}
    with zipfile.ZipFile(apk) as z, open(apk, "rb") as raw:
        for info in z.infolist():
            m = re.fullmatch(r"lib/([^/]+)/[^/]+\.so", info.filename)
            if not m:
                continue
            abi = m.group(1)
            seen[abi] = seen.get(abi, 0) + 1
            if abi not in SIXTY_FOUR_BIT:
                continue
            bad = elf_problem(z.read(info), info.filename)
            if bad:
                problems.append(bad)
            if info.compress_type != zipfile.ZIP_STORED:
                problems.append(f"{info.filename}: compressed in the APK. Libraries must be stored (useLegacyPackaging off)")
                continue
            # the data starts after the local header: 30 bytes, the name and the extra field (read from the file, it can differ from the central one)
            raw.seek(info.header_offset)
            head = raw.read(30)
            name_len, extra_len = struct.unpack("<HH", head[26:30])
            start = info.header_offset + 30 + name_len + extra_len
            if start % PAGE:
                problems.append(f"{info.filename}: starts at byte {start} in the APK, not a multiple of {PAGE}. Run zipalign -P 16 before signing")
    if not seen:
        problems.append("The APK has no native library (lib/<abi>/*.so). The app would not start.")
    elif not any(abi in seen for abi in SIXTY_FOUR_BIT):
        problems.append("The APK has no 64 bit library.")
    return problems


def parse_signers(text):
    """The distinct SHA-256 digests of the signer certificates `apksigner verify --print-certs` prints, in order.

    ApkSignerTool.java (apksig) prints the digest as "<name> certificate SHA-256 digest: <hex>" with a name that depends on
    the signature scheme that verified: "Signer #1" for v1 and v2, and for v3 and v3.1 "Signer (minSdkVersion=24,
    maxSdkVersion=2147483647)" (v3.1 may add " (dev release=true)" after the number). The same certificate can be printed more
    than once, so the distinct ones are returned. Only a "Source Stamp Signer" is left out, because it is not the app's
    signer. Any other name counts, also one nobody has seen yet: a signer too many stops the release, one too few does not."""
    found = re.findall(r"^[ \t]*(.*?)[ \t]*certificate SHA-256 digest:[ \t]*([0-9a-fA-F]{64})\b", text, re.M)
    return list(dict.fromkeys(digest.lower() for name, digest in found if not name.startswith("Source Stamp Signer")))


# ---- the tools ---------------------------------------------------------------------------------------------------

def build_tools(given=None):
    if given:
        return given
    home = os.environ.get("ANDROID_HOME") or os.environ.get("ANDROID_SDK_ROOT")
    if not home or not os.path.isdir(os.path.join(home, "build-tools")):
        raise Problem("No Android build-tools: set ANDROID_HOME or pass --build-tools DIR.")
    # only plain numbers (35.0.0): a preview such as 36.1.0-rc1 may lack a tool or behave differently
    versions = [v for v in os.listdir(os.path.join(home, "build-tools")) if re.fullmatch(r"\d+(\.\d+)*", v)]
    if not versions:
        raise Problem(f"No release build-tools folder in {home}/build-tools. Install one with sdkmanager.")
    return os.path.join(home, "build-tools", max(versions, key=lambda v: [int(p) for p in v.split(".")]))


def run(tool, *args):
    r = subprocess.run([tool, *args], capture_output=True, text=True)
    return r.returncode, r.stdout + r.stderr


def check(apk, package, version, fingerprint, skip_signature, tools):
    """The problems of the APK: an empty list is a pass."""
    problems = []
    if not skip_signature and not fingerprint:
        raise Problem("A signed APK is checked against a certificate: give --fingerprint (or --skip-signature for one that is not signed yet).")
    if not os.path.isfile(apk):
        return [f"There is no file {apk}."]
    code, out = run(os.path.join(tools, "aapt2"), "dump", "badging", apk)
    if code != 0:
        return [f"aapt2 could not read {apk}: {out.strip()}"]
    badge = parse_badging(out)
    if badge["package"] != package:
        problems.append(f"The package id is {badge['package']}, it must be {package}.")
    if badge["debuggable"]:
        problems.append("The app is debuggable. A release must not be.")
    if badge["name"] != version:
        problems.append(f"The version name is {badge['name']}, expected {version}.")
    expected_code = str(version_code(version))
    if badge["code"] != expected_code:
        problems.append(f"The version code is {badge['code']}, version {version} gives {expected_code}.")
    problems += native_problems(apk)
    if not skip_signature:
        code, out = run(os.path.join(tools, "apksigner"), "verify", "--print-certs", apk)
        if code != 0:
            problems.append(f"apksigner does not accept the signature: {out.strip()}")
        else:
            signers = parse_signers(out)
            if not signers:
                problems.append("No signer certificate was recognised in what apksigner printed (it is pasted here, to read the format):\n" + out.strip())
            elif len(signers) != 1:
                problems.append(f"The APK has {len(signers)} different signer certificates, it must have one: " + ", ".join(signers))
            elif fingerprint and signers[0] != fingerprint:
                problems.append(f"The certificate is {signers[0]}, the one in the repo is {fingerprint}.")
            elif signers:
                print(f"certificate SHA-256: {signers[0]}")
    return problems


# ---- the command line --------------------------------------------------------------------------------------------

def fingerprint_arg(value):
    if os.path.isfile(value):
        with open(value) as f:
            found = read_certificate(f.read())
        if found is None:
            raise Problem(f"{value} says 'not set yet', so there is nothing to compare the certificate with.")
        return found
    hexed = re.sub(r"[:\s]", "", value).lower()
    if not re.fullmatch(r"[0-9a-f]{64}", hexed):
        raise Problem(f"{value!r} is neither a file nor a SHA-256 fingerprint.")
    return hexed


def main(argv):
    try:
        if not argv:
            print(__doc__)
            return 2
        cmd, rest = argv[0], argv[1:]
        if cmd == "version":
            if rest and not (len(rest) == 2 and rest[0] == "--from"):
                print(__doc__)
                return 2
            version = rest[1] if rest else cargo_version()
            print(f"{version} {version_code(version)}")
            return 0
        if cmd == "build-tools":
            if rest:
                print(__doc__)
                return 2
            print(build_tools())
            return 0
        if cmd == "certificate":
            if len(rest) > 1 or (rest and rest[0].startswith("--")):
                print(__doc__)
                return 2
            path = rest[0] if rest else CERTIFICATE_FILE
            with open(path) as f:
                found = read_certificate(f.read())
            print("unset" if found is None else found)
            return 0
        if cmd == "check":
            opts = {"--package": PACKAGE, "--version": None, "--fingerprint": None, "--build-tools": None}
            skip = False
            apk = None
            i = 0
            while i < len(rest):
                if rest[i] == "--skip-signature":
                    skip = True
                elif rest[i] in opts and i + 1 < len(rest):
                    opts[rest[i]] = rest[i + 1]
                    i += 1
                elif apk is None and not rest[i].startswith("--"):
                    apk = rest[i]
                else:
                    print(__doc__)
                    return 2
                i += 1
            if apk is None:
                print(__doc__)
                return 2
            version = opts["--version"] or cargo_version()
            fingerprint = fingerprint_arg(opts["--fingerprint"]) if opts["--fingerprint"] else None
            problems = check(apk, opts["--package"], version, fingerprint, skip, build_tools(opts["--build-tools"]))
            for p in problems:
                print(f"PROBLEM: {p}")
            if not problems:
                print(f"{apk}: id, version, debuggable flag, 16 KB pages{'' if skip else ' and signature'} are right")
            return 1 if problems else 0
        print(__doc__)
        return 2
    except Problem as e:
        print(f"PROBLEM: {e}")
        return 1
    except OSError as e:
        print(f"PROBLEM: {e}")
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
