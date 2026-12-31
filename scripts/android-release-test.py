#!/usr/bin/env python3
"""Checks for scripts/android-release.py and for the rules the signed release depends on.
Run: python3 -I scripts/android-release-test.py (the ci workflow's Android job runs it)"""
import importlib.util
import io
import os
import re
import struct
import tempfile
import unittest
import zipfile

here = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(here)
spec = importlib.util.spec_from_file_location("android_release", os.path.join(here, "android-release.py"))
rel = importlib.util.module_from_spec(spec)
spec.loader.exec_module(rel)


def read(*parts):
    with open(os.path.join(ROOT, *parts)) as f:
        return f.read()


def elf(bits=64, aligns=(16384, 16384), order=1, kinds=None):
    """A minimal ELF file: a header and one program header per entry of `aligns`."""
    count = len(aligns)
    kinds = kinds or [1] * count
    if bits == 64:
        head = bytearray(64)
        head[4], head[5] = 2, order
        struct.pack_into("<Q", head, 0x20, 64)
        struct.pack_into("<HH", head, 0x36, 56, count)
        body = b""
        for kind, align in zip(kinds, aligns):
            ph = bytearray(56)
            struct.pack_into("<I", ph, 0, kind)
            struct.pack_into("<Q", ph, 48, align)
            body += bytes(ph)
    else:
        head = bytearray(52)
        head[4], head[5] = 1, order
        struct.pack_into("<I", head, 0x1C, 52)
        struct.pack_into("<HH", head, 0x2A, 32, count)
        body = b""
        for kind, align in zip(kinds, aligns):
            ph = bytearray(32)
            struct.pack_into("<I", ph, 0, kind)
            struct.pack_into("<I", ph, 28, align)
            body += bytes(ph)
    head[0:4] = b"\x7fELF"
    return bytes(head) + body


def apk(libs, aligned=True, stored=True):
    """A zip with the given {name: bytes} libraries, their data starting on a 16 KB boundary when `aligned`."""
    path = tempfile.mktemp(suffix=".apk")
    with zipfile.ZipFile(path, "w") as z:
        z.writestr("AndroidManifest.xml", b"x")
        for name, data in libs.items():
            info = zipfile.ZipInfo(name)
            info.compress_type = zipfile.ZIP_STORED if stored else zipfile.ZIP_DEFLATED
            if aligned:
                pad = 4
                while (z.fp.tell() + 30 + len(name) + pad) % 16384:
                    pad += 1
                info.extra = struct.pack("<HH", 0xD935, pad - 4) + b"\0" * (pad - 4)
            z.writestr(info, data)
    return path


class VersionCode(unittest.TestCase):
    def test_known_values(self):
        self.assertEqual(rel.version_code("0.5.1"), 5001)
        self.assertEqual(rel.version_code("1.0.0"), 1_000_000)
        self.assertEqual(rel.version_code("1.2.3"), 1_002_003)

    def test_every_next_version_has_a_higher_code(self):
        # patch, minor and major steps, across the places where a digit rolls over
        order = ["0.0.1", "0.0.2", "0.0.999", "0.1.0", "0.1.1", "0.5.1", "0.5.2", "0.6.0", "0.999.999", "1.0.0", "1.0.1", "2.0.0", "10.0.0"]
        codes = [rel.version_code(v) for v in order]
        self.assertEqual(codes, sorted(set(codes)))

    def test_a_ten_is_not_smaller_than_a_nine(self):
        self.assertGreater(rel.version_code("0.10.0"), rel.version_code("0.9.9"))
        self.assertGreater(rel.version_code("0.5.10"), rel.version_code("0.5.9"))

    def test_the_biggest_fits_what_android_takes(self):
        self.assertLessEqual(rel.version_code("2000.999.999"), 2_100_000_000)

    def test_what_does_not_fit_or_parse_is_refused(self):
        for bad in ["0.0.0", "0.1000.0", "0.0.1000", "2001.0.0", "1.2", "1.2.3.4", "1.2.3-rc.1", "v1.2.3", "", "1.2.x", "-1.0.0"]:
            with self.assertRaises(rel.Problem, msg=bad):
                rel.version_code(bad)

    def test_cargo_toml_has_a_version_that_works(self):
        v = rel.cargo_version()
        self.assertTrue(rel.version_code(v) > 0)

    def test_cargo_version_is_the_first_version_line(self):
        with tempfile.NamedTemporaryFile("w", suffix=".toml", delete=False) as f:
            f.write('[workspace]\nmembers = []\n[package]\nname = "x"\nversion = "3.4.5"\n[dependencies]\nfoo = { version = "9.9.9" }\n')
        self.assertEqual(rel.cargo_version(f.name), "3.4.5")
        os.unlink(f.name)

    def test_the_command_prints_name_and_code(self):
        out = io.StringIO()
        import contextlib
        with contextlib.redirect_stdout(out):
            self.assertEqual(rel.main(["version", "--from", "0.5.1"]), 0)
        self.assertEqual(out.getvalue().strip(), "0.5.1 5001")


class CertificateFile(unittest.TestCase):
    FP = "AB:" * 31 + "CD"

    def test_not_set_yet_is_none(self):
        self.assertIsNone(rel.read_certificate("# comment\n\nnot set yet\n"))
        self.assertIsNone(rel.read_certificate("Not Set Yet"))

    def test_a_fingerprint_is_normalised(self):
        want = ("ab" * 31) + "cd"
        self.assertEqual(rel.read_certificate(self.FP), want)
        self.assertEqual(rel.read_certificate("# x\n" + want.upper() + "\n"), want)

    def test_anything_else_is_an_error_not_a_quiet_no_apk(self):
        for bad in ["", "# only a comment", "unset", "not set", "ab" * 31, "ab" * 33, "zz" * 32, "not set yet\n" + "ab" * 32, "ab" * 32 + "\n" + "ab" * 32]:
            with self.assertRaises(rel.Problem, msg=bad):
                rel.read_certificate(bad)

    def test_the_file_in_the_repo_is_in_a_state_the_workflow_understands(self):
        rel.read_certificate(read("android", "signing-certificate.txt"))

    def test_a_fingerprint_given_as_a_file_that_is_unset_is_refused(self):
        with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False) as f:
            f.write("not set yet\n")
        with self.assertRaises(rel.Problem):
            rel.fingerprint_arg(f.name)
        os.unlink(f.name)

    def test_a_fingerprint_given_as_text_is_normalised(self):
        self.assertEqual(rel.fingerprint_arg(self.FP), ("ab" * 31) + "cd")


class Elf(unittest.TestCase):
    def test_16k_segments_pass(self):
        self.assertIsNone(rel.elf_problem(elf(64, (16384, 16384)), "a.so"))
        self.assertIsNone(rel.elf_problem(elf(64, (65536,)), "a.so"))

    def test_4k_segment_fails(self):
        self.assertIn("4096", rel.elf_problem(elf(64, (16384, 4096)), "a.so"))

    def test_only_loadable_segments_count(self):
        # a note segment (type 4) aligned to 4 is fine
        self.assertIsNone(rel.elf_problem(elf(64, (16384, 4), kinds=[1, 4]), "a.so"))

    def test_32_bit_headers_are_read_too(self):
        self.assertIsNone(rel.elf_problem(elf(32, (16384,)), "a.so"))
        self.assertIsNotNone(rel.elf_problem(elf(32, (4096,)), "a.so"))

    def test_garbage_is_refused(self):
        self.assertIn("not an ELF", rel.elf_problem(b"hello", "a.so"))
        self.assertIn("little endian", rel.elf_problem(elf(64, (16384,), order=2), "a.so"))
        self.assertIn("cut off", rel.elf_problem(elf(64, (16384,))[:70], "a.so"))
        self.assertIn("no loadable", rel.elf_problem(elf(64, (16384,), kinds=[4]), "a.so"))


class Native(unittest.TestCase):
    def test_good_libraries_pass(self):
        p = apk({"lib/arm64-v8a/libx.so": elf(), "lib/x86_64/libx.so": elf()})
        self.assertEqual(rel.native_problems(p), [])

    def test_a_4k_library_in_a_64_bit_folder_fails(self):
        p = apk({"lib/arm64-v8a/libx.so": elf(64, (4096,))})
        self.assertTrue(any("4096" in x for x in rel.native_problems(p)))

    def test_a_32_bit_library_is_not_held_to_16k(self):
        p = apk({"lib/arm64-v8a/libx.so": elf(), "lib/armeabi-v7a/libx.so": elf(32, (4096,))})
        self.assertEqual(rel.native_problems(p), [])

    def test_a_library_not_on_a_16k_boundary_in_the_zip_fails(self):
        p = apk({"lib/arm64-v8a/libx.so": elf()}, aligned=False)
        self.assertTrue(any("zipalign" in x for x in rel.native_problems(p)))

    def test_a_compressed_library_fails(self):
        p = apk({"lib/arm64-v8a/libx.so": elf()}, aligned=False, stored=False)
        self.assertTrue(any("compressed" in x for x in rel.native_problems(p)))

    def test_no_library_at_all_fails(self):
        self.assertTrue(any("no native library" in x for x in rel.native_problems(apk({}))))

    def test_only_32_bit_libraries_fail(self):
        p = apk({"lib/armeabi-v7a/libx.so": elf(32)})
        self.assertTrue(any("64 bit" in x for x in rel.native_problems(p)))


BADGING = """package: name='nl.itsrene.tune' versionCode='5001' versionName='0.5.1' platformBuildVersionName='17'
sdkVersion:'26'
application-label:'sonostune'
application: label='sonostune' icon='res/mipmap/ic_launcher.xml'
native-code: 'arm64-v8a' 'x86_64'
"""


class Badging(unittest.TestCase):
    def test_the_package_line_is_read(self):
        b = rel.parse_badging(BADGING)
        self.assertEqual((b["package"], b["code"], b["name"], b["debuggable"]), ("nl.itsrene.tune", "5001", "0.5.1", False))

    def test_a_debuggable_app_is_seen(self):
        self.assertTrue(rel.parse_badging(BADGING + "application-debuggable\n")["debuggable"])

    def test_a_word_in_a_label_is_not_the_flag(self):
        self.assertFalse(rel.parse_badging(BADGING.replace("sonostune'\napplication:", "application-debuggable x'\napplication:"))["debuggable"])

    def test_no_package_line_is_an_error(self):
        with self.assertRaises(rel.Problem):
            rel.parse_badging("nothing")

    def test_signers_are_read(self):
        text = "Signer #1 certificate DN: CN=x\nSigner #1 certificate SHA-256 digest: " + "AB" * 32 + "\n"
        self.assertEqual(rel.parse_signers(text), ["ab" * 32])
        self.assertEqual(rel.parse_signers("Verifies\n"), [])
        nested = "Signer (minSdkVersion=33 (dev release=true), maxSdkVersion=2147483647) certificate SHA-256 digest: " + "cd" * 32 + "\n"
        self.assertEqual(rel.parse_signers(nested + signers("ab" * 32, form="v3")), ["cd" * 32, "ab" * 32], "a signer with brackets in its name counts")
        odd = "  Lineage signer 2 certificate SHA-256 digest: " + "ef" * 32 + "\n"
        self.assertEqual(rel.parse_signers(odd + signers("ab" * 32, form="v3")), ["ef" * 32, "ab" * 32], "an unknown kind of signer counts too")
        self.assertEqual(rel.parse_signers(signers("AB" * 32, form="v3")), ["ab" * 32])
        self.assertEqual(rel.parse_signers("Signer certificate SHA-256 digest: " + "ab" * 32 + "\n"), ["ab" * 32])


class JavaSide(unittest.TestCase):
    """The names the Rust library finds by string must survive code shrinking (android/app/proguard-rules.pro)."""

    def rust(self):
        out = ""
        for name in os.listdir(os.path.join(ROOT, "android", "src")):
            out += read("android", "src", name)
        return out

    def test_every_native_function_has_a_native_method_and_the_class_is_kept(self):
        bridge = read("android", "app", "src", "main", "java", "nl", "itsrene", "tune", "Bridge.java")
        natives = set(re.findall(r"Java_nl_itsrene_tune_Bridge_(\w+)", self.rust()))
        self.assertGreater(len(natives), 10)
        declared = set(re.findall(r"\bnative\b[^;(]*?\b(\w+)\s*\(", bridge))
        self.assertEqual(natives - declared, set(), "a Rust function without its native method in Bridge.java")
        rules = read("android", "app", "proguard-rules.pro")
        self.assertRegex(rules, r"(?m)^-keep class nl\.itsrene\.tune\.Bridge \{\s*\*;\s*\}")

    def test_every_method_rust_calls_exists_in_bridge(self):
        bridge = read("android", "app", "src", "main", "java", "nl", "itsrene", "tune", "Bridge.java")
        called = set(re.findall(r'call_static_method\(\s*bridge,\s*jni_str!\("(\w+)"\)', self.rust().replace("\n", " ")))
        self.assertGreater(len(called), 10)
        for name in called:
            self.assertRegex(bridge, r"static\s[^;{=]*\b" + name + r"\s*\(", f"Bridge.{name} is called from Rust but not found")

    def test_rust_looks_up_no_other_class_of_ours_by_name(self):
        # a class found by string needs its own keep rule: this fails when someone adds one
        for name in os.listdir(os.path.join(ROOT, "android", "src")):
            text = read("android", "src", name)
            for m in re.finditer(r"find_class\(\s*jni_str!\(\s*\"([^\"]+)\"", text):
                self.assertFalse(m.group(1).startswith("nl/itsrene"), f"{name} looks up {m.group(1)}: add a keep rule and extend this test")
            self.assertNotIn("nl/itsrene", text, f"{name} names a class of ours: add a keep rule and extend this test")

    def test_the_game_activity_field_the_screen_reader_reads_is_kept(self):
        rules = read("android", "app", "proguard-rules.pro")
        self.assertRegex(rules, r"-keep class com\.google\.androidgamesdk\.\*\* \{\s*\*;\s*\}")

    def test_release_is_not_debuggable_and_shrinks(self):
        gradle = read("android", "app", "build.gradle.kts")
        block = gradle[gradle.index("release {"):]
        self.assertIn("isMinifyEnabled = true", block)
        self.assertIn("isDebuggable = false", block)
        self.assertNotIn("applicationIdSuffix", block)
        self.assertIn('applicationId = "nl.itsrene.tune"', gradle)
        self.assertIn('applicationIdSuffix = ".debug"', gradle)

    def test_nothing_is_backed_up(self):
        self.assertIn('android:allowBackup="false"', read("android", "app", "src", "main", "AndroidManifest.xml"))
        rules = read("android", "app", "src", "main", "res", "xml", "data_extraction_rules.xml")
        self.assertEqual(rules.count("<include"), 0)
        self.assertIn("<cloud-backup>", rules)
        self.assertIn("<device-transfer>", rules)


GOOD_FP = "ab" * 32
OTHER_FP = "cd" * 32

BADGING_FOR = """package: name='{package}' versionCode='{code}' versionName='{name}' platformBuildVersionName='17'
sdkVersion:'26'
application-label:'sonostune'
{debuggable}native-code: 'arm64-v8a' 'x86_64'
"""


def signers(*digests, form="v2"):
    """What `apksigner verify --print-certs` prints, one block per signer. The two forms are the ones ApkSignerTool.java
    (apksig) builds: "Signer #N" when the v1 or v2 scheme verified, and "Signer (minSdkVersion=..., maxSdkVersion=...)" for v3
    and v3.1 (an APK signed with the three schemes lists the certificate once per scheme). "v3" lists each digest once under
    the v3 name, "v3+v3.1" lists it under the v3.1 name and again under the v3 name, as the tool does."""
    def block(name, d):
        return (f"{name} certificate DN: CN=sonostune release\n"
                f"{name} certificate SHA-256 digest: {d}\n"
                f"{name} certificate SHA-1 digest: {'12' * 20}\n"
                f"{name} certificate MD5 digest: {'34' * 16}\n"
                f"{name} key algorithm: RSA\n"
                f"{name} key size (bits): 4096\n"
                f"{name} public key SHA-256 digest: {'56' * 32}\n"
                f"{name} public key SHA-1 digest: {'78' * 20}\n")
    out = ""
    for n, d in enumerate(digests, 1):
        if form == "v2":
            out += block(f"Signer #{n}", d)
        elif form == "v3":
            out += block("Signer (minSdkVersion=26, maxSdkVersion=2147483647)", d)
        elif form == "v3+v3.1":
            out += block("Signer (minSdkVersion=33, maxSdkVersion=2147483647)", d)
            out += block("Signer (minSdkVersion=26, maxSdkVersion=2147483647)", d)
        else:
            raise ValueError(form)
    return out


class FakeTools:
    """A folder with an aapt2 and an apksigner that print what the real ones print, for check()."""

    def __init__(self, badging=None, signed=None, signer_exit=0):
        self.dir = tempfile.mkdtemp()
        badging = BADGING_FOR.format(package="nl.itsrene.tune", code="5001", name="0.5.1", debuggable="") if badging is None else badging
        signed = signers(GOOD_FP) if signed is None else signed
        for name, text, code in (("aapt2", badging, 0), ("apksigner", signed, signer_exit)):
            with open(os.path.join(self.dir, name + ".txt"), "w") as f:
                f.write(text)
            path = os.path.join(self.dir, name)
            with open(path, "w") as f:
                f.write(f'#!/bin/sh\ncat "{path}.txt"\nexit {code}\n')
            os.chmod(path, 0o755)


def run_check(apk_path=None, fingerprint=GOOD_FP, skip=False, version="0.5.1", package="nl.itsrene.tune", **fake):
    tools = FakeTools(**fake)
    apk_path = apk_path or apk({"lib/arm64-v8a/libx.so": elf(), "lib/x86_64/libx.so": elf()})
    import contextlib
    with contextlib.redirect_stdout(io.StringIO()):
        return rel.check(apk_path, package, version, fingerprint, skip, tools.dir)


def badging(**kw):
    values = dict(package="nl.itsrene.tune", code="5001", name="0.5.1", debuggable="")
    values.update(kw)
    return BADGING_FOR.format(**values)


def badging_now():
    """What aapt2 prints for an APK of the version in Cargo.toml, which the command line compares with when it gets no --version."""
    v = rel.cargo_version()
    return badging(name=v, code=str(rel.version_code(v)))


class Check(unittest.TestCase):
    """check() end to end with a fake aapt2 and apksigner: each condition on its own."""

    def says(self, problems, word):
        self.assertTrue(any(word in p for p in problems), f"no problem mentions {word!r}: {problems}")

    def test_the_good_apk_passes(self):
        self.assertEqual(run_check(), [])

    def test_the_good_apk_passes_in_every_format_apksigner_prints(self):
        for form in ("v2", "v3", "v3+v3.1"):
            self.assertEqual(run_check(signed=signers(GOOD_FP, form=form)), [], form)

    def test_the_same_certificate_printed_once_per_scheme_is_one_signer(self):
        self.assertEqual(run_check(signed=signers(GOOD_FP, form="v3+v3.1") + signers(GOOD_FP, form="v2")), [])

    def test_two_different_certificates_fail_in_every_format(self):
        for form in ("v2", "v3", "v3+v3.1"):
            self.says(run_check(signed=signers(GOOD_FP, OTHER_FP, form=form)), "2 different signer certificates")

    def test_a_wrong_certificate_fails_in_every_format(self):
        for form in ("v2", "v3", "v3+v3.1"):
            self.says(run_check(signed=signers(OTHER_FP, form=form)), "the one in the repo")

    def test_a_source_stamp_is_not_a_signer(self):
        stamp = signers(GOOD_FP, form="v3").replace("Signer (minSdkVersion=26, maxSdkVersion=2147483647)", "Source Stamp Signer").replace(GOOD_FP, OTHER_FP)
        self.assertEqual(run_check(signed=signers(GOOD_FP, form="v3") + stamp), [])

    def test_a_certificate_that_is_not_the_one_in_the_repo_fails(self):
        problems = run_check(signed=signers(OTHER_FP))
        self.says(problems, "the one in the repo")
        self.assertEqual(len(problems), 1)

    def test_two_signers_fail_even_when_one_is_right(self):
        self.says(run_check(signed=signers(GOOD_FP, OTHER_FP)), "2 different signer certificates")

    def test_no_signer_listed_fails_and_the_output_is_shown_to_read_the_format(self):
        problems = run_check(signed="Verifies\nSomething new: abc\n")
        self.says(problems, "No signer certificate was recognised")
        self.says(problems, "Something new: abc")

    def test_a_signature_apksigner_refuses_fails(self):
        self.says(run_check(signed="DOES NOT VERIFY\n", signer_exit=1), "does not accept")

    def test_a_right_name_with_a_wrong_version_code_fails(self):
        problems = run_check(badging=badging(code="5002"))
        self.says(problems, "version code is 5002")
        self.assertEqual(len(problems), 1)

    def test_a_right_code_with_a_wrong_name_fails(self):
        self.says(run_check(badging=badging(name="0.5.2")), "version name is 0.5.2")

    def test_a_debuggable_app_fails(self):
        problems = run_check(badging=badging(debuggable="application-debuggable\n"))
        self.says(problems, "debuggable")
        self.assertEqual(len(problems), 1)

    def test_a_wrong_package_id_fails(self):
        problems = run_check(badging=badging(package="nl.itsrene.tune.debug"))
        self.says(problems, "package id is nl.itsrene.tune.debug")
        self.assertEqual(len(problems), 1)

    def test_a_4k_library_fails_through_check_too(self):
        path = apk({"lib/arm64-v8a/libx.so": elf(64, (4096,)), "lib/x86_64/libx.so": elf()})
        self.says(run_check(apk_path=path), "4096")

    def test_a_missing_file_fails(self):
        self.says(run_check(apk_path="/nonexistent/x.apk"), "no file")

    def test_a_signed_apk_without_a_fingerprint_is_refused_not_accepted(self):
        with self.assertRaises(rel.Problem):
            run_check(fingerprint=None)

    def test_skip_signature_needs_no_fingerprint_and_does_not_run_apksigner(self):
        # an apksigner that would fail the APK is not asked
        self.assertEqual(run_check(fingerprint=None, skip=True, signed=signers(OTHER_FP, GOOD_FP), signer_exit=1), [])

    def test_the_command_line_refuses_a_signed_check_without_a_fingerprint(self):
        import contextlib
        tools = FakeTools(badging=badging_now())
        path = apk({"lib/arm64-v8a/libx.so": elf()})
        with contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(rel.main(["check", path, "--build-tools", tools.dir]), 1)
        self.assertIn("--fingerprint", out.getvalue())
        with contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(rel.main(["check", path, "--build-tools", tools.dir, "--fingerprint", GOOD_FP]), 0)

    def test_the_command_line_fails_on_a_wrong_certificate(self):
        import contextlib
        tools = FakeTools(badging=badging_now(), signed=signers(OTHER_FP))
        path = apk({"lib/arm64-v8a/libx.so": elf()})
        with contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(rel.main(["check", path, "--build-tools", tools.dir, "--fingerprint", GOOD_FP]), 1)
        # the certificate is the only thing wrong with it
        self.assertEqual(out.getvalue().count("PROBLEM:"), 1, out.getvalue())
        self.assertIn("certificate", out.getvalue())


class CommandLine(unittest.TestCase):
    def run_main(self, *argv):
        import contextlib
        with contextlib.redirect_stdout(io.StringIO()) as out:
            code = rel.main(list(argv))
        return code, out.getvalue()

    def test_a_misspelled_option_is_refused_not_ignored(self):
        for argv in (["version", "--frm", "1.2.3"], ["version", "--from"], ["version", "1.2.3"], ["version", "--from", "1.2.3", "x"],
                     ["certificate", "--file"], ["certificate", "a", "b"], ["build-tools", "x"], ["nothing"], []):
            code, _ = self.run_main(*argv)
            self.assertEqual(code, 2, argv)

    def test_check_refuses_an_unknown_option(self):
        for argv in (["check", "a.apk", "--fingerprnt", GOOD_FP], ["check", "--skip-sig", "a.apk"], ["check"]):
            code, _ = self.run_main(*argv)
            self.assertEqual(code, 2, argv)

    def test_a_version_with_a_suffix_has_no_code(self):
        code, out = self.run_main("version", "--from", "0.6.0-rc.1")
        self.assertEqual(code, 1)
        self.assertIn("-rc.1", out)


class BuildTools(unittest.TestCase):
    def test_the_newest_release_folder_wins_and_a_preview_is_skipped(self):
        home = tempfile.mkdtemp()
        for v in ("34.0.0", "35.0.1", "36.0.0", "36.1.0-rc1", "37.0.0-preview", "9.0.0", "notes"):
            os.makedirs(os.path.join(home, "build-tools", v))
        old = os.environ.get("ANDROID_HOME")
        os.environ["ANDROID_HOME"] = home
        try:
            self.assertEqual(rel.build_tools(), os.path.join(home, "build-tools", "36.0.0"))
            os.makedirs(os.path.join(home, "build-tools", "10.0.0"))
            self.assertEqual(rel.build_tools(), os.path.join(home, "build-tools", "36.0.0"), "10 is not above 36")
        finally:
            if old is None:
                del os.environ["ANDROID_HOME"]
            else:
                os.environ["ANDROID_HOME"] = old

    def test_only_previews_is_an_error(self):
        home = tempfile.mkdtemp()
        os.makedirs(os.path.join(home, "build-tools", "36.1.0-rc1"))
        old = os.environ.get("ANDROID_HOME")
        os.environ["ANDROID_HOME"] = home
        try:
            with self.assertRaises(rel.Problem):
                rel.build_tools()
        finally:
            if old is None:
                del os.environ["ANDROID_HOME"]
            else:
                os.environ["ANDROID_HOME"] = old

    def test_the_workflows_never_pick_a_folder_with_ls_and_sort(self):
        for name in ("release.yml", "android-e2e.yml"):
            self.assertNotIn("sort -V", read(".github", "workflows", name), name)


class Gradle(unittest.TestCase):
    def test_the_version_is_asked_lazily_and_only_a_release_may_fail(self):
        gradle = read("android", "app", "build.gradle.kts")
        self.assertIn("onVariants", gradle)
        self.assertIn("providers.provider { versionFor(release) }", gradle)
        self.assertRegex(gradle, r'if \(release\) throw GradleException')
        self.assertIn('Pair("0.0.0-debug", 1)', gradle)
        # nothing at the top level of the file runs the script
        self.assertEqual(gradle.count("providers.exec"), 1)
        self.assertLess(gradle.index("fun versionFor"), gradle.index("providers.exec"))
        self.assertLess(gradle.index("providers.exec"), gradle.index("android {"))


# ---- the release workflow, read without a YAML library (the script runs with -I on a bare runner) ---------------------

def jobs_of(text):
    """{job name: its lines}: every line indented two spaces and ending in a colon under `jobs:` starts a job."""
    lines = text.split("\n")
    start = lines.index("jobs:") + 1
    out, name = {}, None
    for line in lines[start:]:
        m = re.fullmatch(r"  ([\w-]+):\s*", line)
        if m:
            name = m.group(1)
            out[name] = []
        elif name is not None:
            out[name].append(line)
    return out


def steps_of(job_lines):
    """[(step name, its lines)]: a step starts at a line indented six spaces with a dash."""
    steps, cur = [], None
    in_steps = False
    for line in job_lines:
        if line.startswith("    steps:"):
            in_steps = True
            continue
        if not in_steps:
            continue
        if line.startswith("      - "):
            cur = [line]
            steps.append(cur)
        elif cur is not None:
            cur.append(line)
    named = []
    for st in steps:
        m = re.search(r"name:\s*(.+)", "\n".join(st))
        named.append((m.group(1).strip() if m else st[0].strip(), st))
    return named


def job_if(job_lines):
    """The text of the job's own `if:` (a folded or one line value), or None."""
    for n, line in enumerate(job_lines):
        if line.startswith("    if:"):
            value = line.split(":", 1)[1].strip()
            if value in (">-", ">", "|", "|-"):
                parts = []
                for more in job_lines[n + 1:]:
                    if more.startswith("      "):
                        parts.append(more.strip())
                    else:
                        break
                return " ".join(parts)
            return value
        if line.startswith("    steps:"):
            break
    return None


def job_needs(job_lines):
    for line in job_lines:
        m = re.fullmatch(r"    needs:\s*(.+)", line)
        if m:
            v = m.group(1).strip()
            return [x.strip() for x in v.strip("[]").split(",")]
    return []


TOKEN = re.compile(r"\s*(\|\||&&|==|!=|!|\(|\)|,|'(?:[^']|'')*'|[\w.\-]+\(?)")


def evaluate(expr, ctx):
    """A small evaluator of the GitHub expression subset the release workflow uses: ! && || == != parentheses, 'strings',
    context names (missing ones are ''), cancelled(), always(), success(), startsWith(a, b). `ctx` maps a dotted name to a value."""
    expr = expr.strip()
    m = re.fullmatch(r"\$\{\{(.*)\}\}", expr, re.S)
    if m:
        expr = m.group(1)
    tokens, pos = [], 0
    expr = expr.strip()
    while pos < len(expr):
        t = TOKEN.match(expr, pos)
        if not t:
            raise ValueError(f"cannot read {expr[pos:pos + 20]!r}")
        tokens.append(t.group(1))
        pos = t.end()
        while pos < len(expr) and expr[pos].isspace():
            pos += 1
    i = [0]

    def peek():
        return tokens[i[0]] if i[0] < len(tokens) else None

    def take():
        i[0] += 1
        return tokens[i[0] - 1]

    def truthy(v):
        return v not in ("", None, False, 0)

    def parse_or():
        v = parse_and()
        while peek() == "||":
            take()
            r = parse_and()
            v = v if truthy(v) else r
        return v

    def parse_and():
        v = parse_eq()
        while peek() == "&&":
            take()
            r = parse_eq()
            v = r if truthy(v) else v
        return v

    def parse_eq():
        v = parse_unary()
        while peek() in ("==", "!="):
            op = take()
            r = parse_unary()
            same = str(v).lower() == str(r).lower()
            v = same if op == "==" else not same
        return v

    def parse_unary():
        if peek() == "!":
            take()
            return not truthy(parse_unary())
        return parse_primary()

    def parse_primary():
        t = take()
        if t == "(":
            v = parse_or()
            assert take() == ")"
            return v
        if t.startswith("'"):
            return t[1:-1].replace("''", "'")
        if t.endswith("("):
            name = t[:-1]
            args = []
            if peek() != ")":
                args.append(parse_or())
                while peek() == ",":
                    take()
                    args.append(parse_or())
            assert take() == ")"
            if name == "cancelled":
                return bool(ctx.get("__cancelled"))
            if name == "always":
                return True
            if name == "success":
                return bool(ctx.get("__success", True))
            if name == "startsWith":
                return str(args[0]).lower().startswith(str(args[1]).lower())
            raise ValueError(f"unknown function {name}")
        if t in ("true", "false"):
            return t == "true"
        return ctx.get(t, "")

    v = parse_or()
    if i[0] != len(tokens):
        raise ValueError(f"left over: {tokens[i[0]:]}")
    return v


def runs(job_lines, ctx):
    """Whether GitHub starts the job: its `if`, and, when that has no status function, an implicit success() of every need."""
    cond = job_if(job_lines)
    needs = job_needs(job_lines)
    has_status = cond is not None and re.search(r"\b(always|cancelled|success|failure)\(\)", cond)
    if not has_status:
        if any(ctx.get(f"needs.{n}.result") != "success" for n in needs) or ctx.get("__cancelled"):
            return False
    if cond is None:
        return True
    return bool(evaluate(cond, ctx))


def world(event="push", ref="refs/tags/v0.6.0", apk="false", rehearsal="false", cancelled=False, **results):
    """The context of a run. `results` are the results of the jobs: macos=..., windows=..., linux=..., android=..., android_sign=...
    By default every platform build succeeded and the APK jobs were skipped."""
    base = dict(check="success", macos="success", windows="success", linux="success", android="skipped", android_sign="skipped")
    base.update(results)
    ctx = {"github.event_name": event, "github.ref": ref, "needs.check.outputs.apk": apk, "needs.check.outputs.rehearsal": rehearsal, "__cancelled": cancelled}
    for k, v in base.items():
        ctx[f"needs.{k.replace('_', '-')}.result"] = v
    return ctx


class Workflow(unittest.TestCase):
    """What the release workflow must keep doing: who may reach the key, and when a release is published."""

    @classmethod
    def setUpClass(cls):
        cls.text = read(".github", "workflows", "release.yml")
        cls.jobs = jobs_of(cls.text)

    def job_text(self, name):
        return "\n".join(self.jobs[name])

    def test_the_jobs_are_read_the_way_the_other_tests_assume(self):
        self.assertEqual(set(self.jobs), {"check", "macos", "windows", "linux", "android", "android-sign", "publish"})
        self.assertEqual(job_needs(self.jobs["publish"]), ["check", "macos", "windows", "linux", "android", "android-sign"])
        self.assertEqual(job_needs(self.jobs["android-sign"]), ["check", "android"])

    # ---- the key

    def test_only_the_signing_job_names_the_environment_that_holds_the_key(self):
        for name, lines in self.jobs.items():
            has = any(re.match(r"    environment:", l) for l in lines)
            self.assertEqual(has, name == "android-sign", name)
        self.assertRegex(self.job_text("android-sign"), r"(?m)^    environment: android-release\s*$")
        self.assertEqual(len(re.findall(r"(?m)^\s*environment:", self.text)), 1)

    def test_secrets_appear_only_in_the_env_of_the_sign_step(self):
        found = [(n, l.strip()) for n, l in enumerate(self.text.split("\n")) if "secrets." in l or "secrets:" in l or "secrets[" in l]
        self.assertEqual([l for _, l in found], ["KEYSTORE_BASE64: ${{ secrets.ANDROID_KEYSTORE_BASE64 }}", "KEYSTORE_PASSWORD: ${{ secrets.ANDROID_KEYSTORE_PASSWORD }}"])
        sign = dict(steps_of(self.jobs["android-sign"]))["Sign"]
        sign_text = "\n".join(sign)
        env_part = sign_text.split("env:", 1)[1].split("run:", 1)[0]
        for _, l in found:
            self.assertIn(l, env_part)
        self.assertNotIn("secrets", sign_text.split("run:", 1)[1])
        self.assertNotIn("secrets", self.text.split("jobs:", 1)[0], "a workflow level env or output holds a secret")
        self.assertNotIn("inherit", self.text)

    def test_no_job_output_carries_anything_but_the_two_check_flags(self):
        for name, lines in self.jobs.items():
            outs = [l.strip() for l in lines if re.match(r"      (apk|rehearsal):", l)]
            if name != "check":
                self.assertEqual(outs, [], name)
        self.assertEqual(len(re.findall(r"(?m)^    outputs:", self.text)), 1)

    def test_the_github_token_is_only_in_publish(self):
        for name, lines in self.jobs.items():
            has = any("github.token" in l or "GITHUB_TOKEN" in l or "secrets.GITHUB_TOKEN" in l for l in lines)
            self.assertEqual(has, name == "publish", name)

    def test_write_permissions_are_only_in_publish(self):
        for name, lines in self.jobs.items():
            has = any(re.search(r": write\b", l) for l in lines)
            self.assertEqual(has, name == "publish", name)
        self.assertNotRegex(self.text.split("jobs:", 1)[0], r": write\b")

    def test_the_key_file_is_deleted_whatever_the_signing_did(self):
        steps = dict(steps_of(self.jobs["android-sign"]))
        step = "\n".join(steps["Delete the key"])
        self.assertRegex(step, r"(?m)^\s+if: always\(\)\s*$")
        self.assertIn("release-key.p12", step)
        order = [n for n, _ in steps_of(self.jobs["android-sign"])]
        self.assertLess(order.index("Sign"), order.index("Delete the key"))
        self.assertLess(order.index("Delete the key"), order.index("Check the signed APK"))

    def test_the_passwords_are_read_from_the_environment_and_only_the_apk_is_uploaded(self):
        sign = "\n".join(dict(steps_of(self.jobs["android-sign"]))["Sign"])
        self.assertIn("--ks-pass env:KEYSTORE_PASSWORD", sign)
        self.assertIn("--key-pass env:KEYSTORE_PASSWORD", sign)
        self.assertNotRegex(sign, r"(--ks-pass|--key-pass) pass:")
        self.assertIn("umask 077", sign)
        for name, lines in self.jobs.items():
            text = "\n".join(lines)
            for m in re.finditer(r"upload-artifact@[^\n]*\n(?:\s+(?:with|name|path|if-no-files-found|retention-days):[^\n]*\n)+", text):
                path = re.search(r"path:\s*(\S+)", m.group(0)).group(1)
                self.assertNotIn("RUNNER_TEMP", path)
                self.assertNotIn(".p12", path)
                if name == "android-sign":
                    self.assertEqual(path, "dist/sonostune-android.apk")
        self.assertNotIn("actions/cache", self.text)
        self.assertNotIn("GITHUB_ENV", self.text)
        self.assertNotIn("GITHUB_OUTPUT", "\n".join(dict(steps_of(self.jobs["android-sign"]))["Sign"]))

    def test_every_check_of_a_signed_apk_names_the_certificate_file(self):
        calls = re.findall(r"android-release\.py check [^\n]*", self.text)
        self.assertEqual(len(calls), 3, calls)
        for c in calls:
            self.assertTrue("--skip-signature" in c or "--fingerprint android/signing-certificate.txt" in c, c)
        self.assertEqual(sum("--skip-signature" in c for c in calls), 1)
        publish = self.job_text("publish")
        self.assertIn("check dist/sonostune-android.apk --fingerprint android/signing-certificate.txt", publish)

    # ---- who runs when

    def test_the_signing_job_runs_only_for_a_pushed_tag_that_wants_an_apk_after_the_build_worked(self):
        sign = self.jobs["android-sign"]
        good = world(apk="true", android="success")
        self.assertTrue(runs(sign, good))
        self.assertFalse(runs(sign, world(apk="true", android="success", ref="refs/heads/main")), "a branch")
        self.assertFalse(runs(sign, world(apk="true", android="success", event="workflow_dispatch", ref="refs/heads/main")), "a run by hand")
        self.assertFalse(runs(sign, world(apk="true", android="success", event="workflow_dispatch")), "a run by hand on a tag")
        self.assertFalse(runs(sign, world(apk="false", android="success")), "no APK wanted")
        self.assertFalse(runs(sign, world(apk="false", rehearsal="true", android="success", event="workflow_dispatch")), "a rehearsal")
        self.assertFalse(runs(sign, world(apk="true", android="failure")), "the build failed")
        self.assertFalse(runs(sign, world(apk="true", android="skipped")), "the build did not run")
        self.assertFalse(runs(sign, world(apk="true", android="success", check="failure")), "the check failed")
        self.assertFalse(runs(sign, world(apk="true", android="success", cancelled=True)), "cancelled")

    def test_the_unsigned_build_runs_when_an_apk_is_wanted_or_rehearsed(self):
        android = self.jobs["android"]
        self.assertFalse(runs(android, world()))
        self.assertTrue(runs(android, world(apk="true")))
        self.assertTrue(runs(android, world(rehearsal="true", event="workflow_dispatch")))
        self.assertFalse(runs(android, world(apk="true", check="failure")))

    def test_publish_runs_for_each_situation_as_it_should(self):
        pub = self.jobs["publish"]
        cases = [
            ("no certificate set: the release goes ahead without an APK", world(), True),
            ("certificate set, APK built and signed", world(apk="true", android="success", android_sign="success"), True),
            ("the APK build failed", world(apk="true", android="failure", android_sign="skipped"), False),
            ("the signing failed", world(apk="true", android="success", android_sign="failure"), False),
            ("the signing job was left out although an APK is wanted", world(apk="true", android="success", android_sign="skipped"), False),
            ("the signing was cancelled", world(apk="true", android="success", android_sign="cancelled"), False),
            ("the Mac build failed", world(macos="failure"), False),
            ("the Windows build failed", world(windows="failure"), False),
            ("the Linux build failed", world(linux="failure"), False),
            ("another platform failed while the APK is fine", world(apk="true", android="success", android_sign="success", linux="failure"), False),
            ("a platform was skipped", world(windows="skipped"), False),
            ("the check failed", world(check="failure"), False),
            ("the run was cancelled", world(cancelled=True), False),
            ("the run was cancelled with an APK", world(apk="true", android="success", android_sign="success", cancelled=True), False),
            ("a run by hand on a branch", world(event="workflow_dispatch", ref="refs/heads/main"), False),
            ("a run by hand on a tag", world(event="workflow_dispatch"), False),
            ("a push to a branch", world(ref="refs/heads/main"), False),
            ("a rehearsal never publishes", world(event="workflow_dispatch", rehearsal="true", android="success"), False),
            ("not even when a rehearsal looks like a finished release", world(event="workflow_dispatch", rehearsal="true", android="success", android_sign="success", apk="true"), False),
        ]
        for what, ctx, want in cases:
            self.assertEqual(runs(pub, ctx), want, what)

    def test_the_rehearsal_input_exists_and_is_off_by_default(self):
        head = self.text.split("jobs:", 1)[0]
        self.assertRegex(head, r"android_rehearsal:\s*\n(?:\s+.*\n)*?\s+type: boolean\s*\n\s+default: false")
        check = self.job_text("check")
        self.assertIn("github.event_name == 'workflow_dispatch' && inputs.android_rehearsal", check)

    def test_the_expression_reader_itself(self):
        c = {"a": "x", "needs.j.result": "success", "__cancelled": False}
        self.assertTrue(evaluate("${{ !cancelled() && a == 'x' && (needs.j.result == 'success' || false) }}", c))
        self.assertFalse(evaluate("a == 'y' || needs.j.result == 'failure'", c))
        self.assertTrue(evaluate("startsWith(github.ref, 'refs/tags/')", {"github.ref": "refs/tags/v1"}))
        self.assertFalse(evaluate("!cancelled()", {"__cancelled": True}))

    def test_no_shell_trace(self):
        self.assertNotRegex(self.text, r"set -[a-z]*x|bash -x")

    def test_the_apk_name_is_the_one_the_docs_and_checksums_use(self):
        self.assertTrue("sonostune-android.apk" in self.text, "the APK name is missing from release.yml")

    def test_only_official_actions(self):
        for m in re.finditer(r"uses: ([\w.-]+)/", self.text):
            self.assertIn(m.group(1), ("actions", "dtolnay"), m.group(0))


if __name__ == "__main__":
    unittest.main()
