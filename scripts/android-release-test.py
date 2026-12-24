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


class Workflow(unittest.TestCase):
    """Things about the release workflow that must not change quietly."""

    def setUp(self):
        self.text = read(".github", "workflows", "release.yml")

    def test_no_secret_is_written_inside_a_script(self):
        # secrets reach a script through env only, so they cannot end up in the shell's command line or a trace
        for m in re.finditer(r"(?ms)^\s+run: \|?\n?(.*?)(?=^\s+- |\Z)", self.text):
            self.assertNotIn("secrets.", m.group(1))

    def test_no_shell_trace(self):
        self.assertNotRegex(self.text, r"set -[a-z]*x|bash -x")

    def test_the_apk_name_is_the_one_the_docs_and_checksums_use(self):
        self.assertTrue("sonostune-android.apk" in self.text, "the APK name is missing from release.yml")

    def test_only_official_actions(self):
        for m in re.finditer(r"uses: ([\w.-]+)/", self.text):
            self.assertIn(m.group(1), ("actions", "dtolnay"), m.group(0))


if __name__ == "__main__":
    unittest.main()
