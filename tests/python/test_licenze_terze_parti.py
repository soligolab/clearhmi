"""Tests of scripts/licenze_terze_parti.py (the third-party notices generator).

Run: python3 -I tests/python/test_licenze_terze_parti.py
They use temporary folders and the real third-party/ texts; no cargo, no pnpm.
"""

import contextlib
import importlib.util
import io
import sys
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("licenze_terze_parti", REPO / "scripts" / "licenze_terze_parti.py")
lic = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = lic  # dataclasses look the module up by name
SPEC.loader.exec_module(lic)


def chosen(expression):
    return lic.describe_licence(expression)[1]


class SpdxTest(unittest.TestCase):
    def test_choice_prefers_the_permissive_licence(self):
        self.assertEqual(chosen("MIT OR GPL-3.0-only"), "MIT")
        self.assertEqual(chosen("Unlicense OR MIT"), "MIT")
        self.assertEqual(chosen("Apache-2.0 OR BSL-1.0"), "Apache-2.0")
        self.assertEqual(chosen("BSD-3-Clause OR Apache-2.0"), "Apache-2.0")

    def test_slash_is_or(self):
        self.assertEqual(chosen("MIT/Apache-2.0"), "MIT")
        self.assertEqual(chosen("Apache-2.0 / MIT"), "MIT")

    def test_and_keeps_every_licence_once(self):
        self.assertEqual(chosen("ISC AND (Apache-2.0 OR ISC)"), "ISC AND Apache-2.0")
        self.assertEqual(chosen("(MIT OR Apache-2.0) AND Unicode-3.0"), "MIT AND Unicode-3.0")
        self.assertEqual(chosen("MIT AND (MIT OR Apache-2.0)"), "MIT")

    def test_with_binds_tighter_than_or(self):
        self.assertEqual(chosen("Apache-2.0 WITH LLVM-exception OR MIT"), "MIT")
        self.assertEqual(chosen("Apache-2.0 WITH LLVM-exception OR Apache-2.0"), "Apache-2.0")
        node = lic.parse_spdx("Apache-2.0 WITH LLVM-exception")
        self.assertEqual(node, lic.Leaf("Apache-2.0", "LLVM-exception"))

    def test_no_choice_means_no_chosen_licence(self):
        self.assertIsNone(chosen("MPL-2.0"))
        self.assertIsNone(chosen("MIT AND Zlib"))
        self.assertEqual(lic.describe_licence("MIT AND Zlib")[2], ["MIT", "Zlib"])

    def test_lowercase_operators(self):
        self.assertEqual(chosen("MIT or Apache-2.0"), "MIT")

    def test_bad_expressions_stop(self):
        for bad in ("", "MIT OR", "(MIT", "MIT)", "AND MIT", "MIT WITH", "MIT Apache-2.0"):
            with self.subTest(bad=bad), self.assertRaises(lic.NoticeError):
                lic.parse_spdx(bad)


class PolicyTest(unittest.TestCase):
    """The licence guard: which expressions pass for which kind of component."""

    def allowed(self, expression, kind="code", name="x"):
        return lic.licence_problem(name, expression, kind) is None

    def test_permissive_and_mpl_pass(self):
        for expression in ("MIT", "Apache-2.0", "BSD-3-Clause", "ISC", "Zlib", "Unicode-3.0", "MPL-2.0",
                           "Unlicense OR MIT", "CDLA-Permissive-2.0", "(MIT OR Apache-2.0) AND Unicode-3.0"):
            with self.subTest(expression=expression):
                self.assertTrue(self.allowed(expression))

    def test_copyleft_passes_only_inside_an_or(self):
        self.assertTrue(self.allowed("MIT OR GPL-3.0-only"))
        self.assertTrue(self.allowed("LGPL-2.1-or-later OR MIT"))
        for expression in ("GPL-3.0-only", "AGPL-3.0-only", "LGPL-2.1-or-later", "MIT AND GPL-2.0-only",
                           "GPL-2.0-only WITH Classpath-exception-2.0", "SSPL-1.0", "EPL-2.0"):
            with self.subTest(expression=expression):
                self.assertFalse(self.allowed(expression))

    def test_unknown_or_missing_licence_is_refused(self):
        for expression in ("Unknown", "", "see LICENSE", "LicenseRef-SWS-Commercial"):
            with self.subTest(expression=expression):
                self.assertFalse(self.allowed(expression))

    def test_exceptions(self):
        self.assertTrue(self.allowed("Apache-2.0 WITH LLVM-exception"))
        self.assertTrue(self.allowed("Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT"))
        self.assertFalse(self.allowed("Apache-2.0 WITH Unknown-exception"))

    def test_asset_licences_only_for_assets(self):
        for expression in ("OFL-1.1", "CC0-1.0", "CC-BY-4.0", "Bitstream-Vera"):
            with self.subTest(expression=expression):
                self.assertTrue(self.allowed(expression, "asset"))
                self.assertFalse(self.allowed(expression, "code"))
        self.assertTrue(self.allowed("CC0-1.0 OR MIT-0 OR Apache-2.0"))  # constant_time_eq
        self.assertFalse(self.allowed("CC-BY-NC-4.0", "asset"))
        self.assertIn("assets only", lic.licence_problem("x", "OFL-1.1", "code"))

    def test_named_exception_needs_name_and_licence(self):
        realtek = "LicenseRef-Realtek-rtlwifi-firmware"
        self.assertTrue(self.allowed(realtek, "firmware", "Realtek rtlwifi firmware"))
        self.assertFalse(self.allowed(realtek, "firmware", "Another firmware"))
        self.assertFalse(self.allowed("LicenseRef-Other", "firmware", "Realtek rtlwifi firmware"))

    def test_the_used_licence_must_be_allowed(self):
        # The choice prefers MIT with an unknown exception to Apache-2.0: the
        # expression is allowed, but the licence the notices use is not.
        problem = lic.licence_problem("x", "MIT WITH Unknown-exception OR Apache-2.0", "code")
        self.assertIn("PREFERENCE", problem)

    def test_code_never_uses_an_asset_licence_when_it_has_a_choice(self):
        # An asset licence in PREFERENCE before a code licence would make the
        # guard red on a code package that offers an allowed licence.
        worst_code = max(lic.rank(licence) for licence in lic.ALLOWED)
        for licence in lic.ASSET_ONLY:
            with self.subTest(licence=licence):
                self.assertGreater(lic.rank(licence), worst_code)
        for expression in ("CC0-1.0 OR MPL-2.0", "CC0-1.0 OR Unlicense", "OFL-1.1 OR CDLA-Permissive-2.0"):
            with self.subTest(expression=expression):
                self.assertTrue(self.allowed(expression))
        self.assertEqual(chosen("CC0-1.0 OR MIT-0 OR Apache-2.0"), "MIT-0")  # constant_time_eq: unchanged

    def test_every_allowed_licence_has_a_preference(self):
        # CC-BY-4.0 and Bitstream-Vera are never one branch of a choice today.
        for licence in lic.ALLOWED | (lic.ASSET_ONLY - {"CC-BY-4.0", "Bitstream-Vera"}):
            with self.subTest(licence=licence):
                self.assertLess(lic.rank(licence), len(lic.PREFERENCE))

    def test_licence_problems_names_the_component(self):
        groups = [[lic.Component("bad", "1.0.0", "GPL-3.0-only", None, None, [])],
                  [lic.Component("@fontsource/x", "5.0.0", "OFL-1.1", None, None, [], kind="asset")],
                  [lic.Component("good", "1.0.0", "MIT", None, None, [])]]
        problems = lic.licence_problems(groups)
        self.assertEqual(len(problems), 1)
        self.assertTrue(problems[0].startswith("bad 1.0.0 (code): "))

    def test_valuta_exit_codes(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(lic.main(["--valuta", "MIT OR GPL-3.0-only"]), 0)
            self.assertEqual(lic.main(["--valuta", "GPL-3.0-only"]), 1)
            self.assertEqual(lic.main(["--valuta", "CC-BY-4.0", "--tipo", "asset"]), 0)
        self.assertIn("refused: GPL-3.0-only", out.getvalue())


class GuardMainTest(unittest.TestCase):
    """--controlla and --scrivi on given components: no cargo, no pnpm."""

    GOOD = [[lic.Component("good", "1.0.0", "MIT", None, None, [lic.TextRef("LICENSE", "MIT, Jane")])]]
    BAD = [[lic.Component("bad", "1.0.0", "GPL-3.0-only", None, None, [lic.TextRef("COPYING", "GPL")])]]

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.out = Path(self.tmp.name) / "notices.txt"
        self.collect = lic.collect

    def tearDown(self):
        lic.collect = self.collect
        self.tmp.cleanup()

    def main(self, *argv, groups=None, error=None):
        def fake():
            if error:
                raise lic.NoticeError(error)
            return groups
        lic.collect = fake
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = lic.main([*argv, "--uscita", str(self.out)])
        return code, out.getvalue() + err.getvalue()

    def test_up_to_date_and_allowed_is_green(self):
        self.out.write_bytes(lic.render(self.GOOD).encode("utf-8"))
        code, text = self.main("--controlla", groups=self.GOOD)
        self.assertEqual(code, 0, text)
        self.assertIn("every licence allowed", text)

    def test_a_licence_not_allowed_is_red_even_with_the_file_up_to_date(self):
        self.out.write_bytes(lic.render(self.BAD).encode("utf-8"))
        code, text = self.main("--controlla", groups=self.BAD)
        self.assertEqual(code, 1)
        self.assertIn("bad 1.0.0 (code)", text)
        self.assertNotIn("out of date", text)

    def test_a_missing_file_is_red(self):
        code, text = self.main("--controlla", groups=self.GOOD)
        self.assertEqual(code, 1)
        self.assertIn("out of date", text)

    def test_inputs_that_cannot_be_read_exit_2(self):
        code, text = self.main("--controlla", error="the source of x 1.0.0 is missing")
        self.assertEqual(code, 2)
        self.assertIn("the source of x 1.0.0 is missing", text)
        self.assertFalse(self.out.exists())

    def test_scrivi_writes_the_file_and_still_refuses_the_licence(self):
        code, text = self.main("--scrivi", groups=self.BAD)
        self.assertEqual(code, 1)
        self.assertEqual(self.out.read_bytes(), lic.render(self.BAD).encode("utf-8"))
        self.assertIn("bad 1.0.0 (code)", text)


class TextTest(unittest.TestCase):
    def test_normalize(self):
        self.assertEqual(lic.normalize("\n\nA  \r\nB\rC\f\n\n"), "A\nB\nC")

    def test_read_text_drops_the_bom(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "LICENSE"
            path.write_bytes(b"\xef\xbb\xbfMIT text\r\n")
            self.assertEqual(lic.read_text(path), "MIT text")

    def test_same_text_once_even_with_other_spaces(self):
        table = lic.TextTable()
        first = table.ref("Permission is granted\nto anyone")
        self.assertEqual(table.ref("Permission  is granted to\nanyone"), first)
        self.assertNotEqual(table.ref("Another text"), first)
        self.assertEqual(len(table.order), 2)
        self.assertEqual(first, "[L0001]")

    def test_generic_mit_text_has_no_developer_note(self):
        text = lic.generic_text("MIT")
        self.assertTrue(text.startswith("MIT License"))
        self.assertNotIn("third-party/", text)

    def test_generic_text_missing_stops(self):
        with self.assertRaises(lic.NoticeError):
            lic.generic_text("LicenseRef-Nothing")

    def test_licence_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name in ("LICENSE-MIT", "COPYING", "NOTICE", "license.rs", "README.md", "Cargo.toml"):
                (root / name).write_text("x")
            (root / "LICENSES").mkdir()
            (root / "LICENSES" / "MIT.txt").write_text("x")
            names = [p.relative_to(root).as_posix() for p in lic.licence_files(root)]
            self.assertEqual(names, ["COPYING", "LICENSE-MIT", "LICENSES/MIT.txt", "NOTICE"])

    def test_header_comment(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "qrcode.js"
            path.write_text("//------\n//\n// Copyright (c) 2009 Someone\n//  MIT\n//------\n\nvar x;\n// later\n")
            self.assertEqual(lic.header_comment(path), "Copyright (c) 2009 Someone\n MIT")

    def test_c_licence_comment(self):
        with tempfile.TemporaryDirectory() as tmp:
            block = Path(tmp) / "tlsf.h"
            block.write_text(
                "#ifndef X\n/* Not this one */\n/*\n** Copyright (c) 2006, Someone\n"
                "**     * Redistributions in binary form must reproduce\n*/\nint x;\n"
            )
            self.assertEqual(
                lic.c_licence_comment(block),
                "Copyright (c) 2006, Someone\n    * Redistributions in binary form must reproduce",
            )
            slashes = Path(tmp) / "printf.c"
            slashes.write_text("/////////\n// \\author (c) Marco\n//\n// MIT\n/////////\n\nint y;\n")
            self.assertEqual(lic.c_licence_comment(slashes), "\\author (c) Marco\n\nMIT")
            bare = Path(tmp) / "bare.c"
            bare.write_text("/* nothing here */\nint z;\n")
            with self.assertRaises(lic.NoticeError):
                lic.c_licence_comment(bare)


class CargoTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        (self.root / "ws").mkdir()
        (self.root / "ws" / "Cargo.toml").write_text(
            '[workspace]\nmembers = []\n[workspace.package]\nrepository = "https://example.org/sws/"\n'
        )
        (self.root / "patches" / "lvgl").mkdir(parents=True)

    def tearDown(self):
        self.tmp.cleanup()

    def crate(self, rel, files=()):
        root = self.root / rel
        root.mkdir(parents=True, exist_ok=True)
        (root / "Cargo.toml").write_text("[package]\n")
        for name, text in files:
            (root / name).parent.mkdir(parents=True, exist_ok=True)
            (root / name).write_text(text)
        return str(root / "Cargo.toml")

    def package(self, name, version, manifest, licence, source="registry+https://github.com/rust-lang/crates.io-index",
                authors=(), licence_file=None):
        return {
            "id": f"{name} {version}", "name": name, "version": version, "manifest_path": manifest,
            "license": licence, "license_file": licence_file, "source": source, "authors": list(authors),
        }

    def metadata(self, packages, members):
        return {
            "packages": packages,
            "workspace_members": members,
            "workspace_root": str(self.root / "ws"),
            "resolve": {"nodes": [{"id": p["id"]} for p in packages]},
        }

    def test_components(self):
        packages = [
            self.package("own", "1.0.0", self.crate("ws/own"), "AGPL-3.0-only OR LicenseRef-SWS-Commercial", source=None),
            self.package("withfile", "0.2.0", self.crate("reg/withfile", [("LICENSE-MIT", "MIT, Jane")]), "MIT OR Apache-2.0"),
            self.package("nofile", "0.18.0", self.crate("reg/nofile"), "MPL-2.0", authors=["A <a@x>", "B"]),
            self.package("lvgl", "0.6.2", self.crate("vendor/lvgl"), "MIT", source=None, authors=["R"]),
            self.package("other-sws", "1.0.0", self.crate("tools/other"), "AGPL-3.0-only OR LicenseRef-SWS-Commercial",
                         source=None),
        ]
        metadata = self.metadata(packages, ["own 1.0.0"])
        shipped = {(p["name"], p["version"]) for p in packages}
        components = lic.rust_components(metadata, shipped, repo_root=self.root)
        self.assertEqual([c.name for c in components], ["lvgl", "nofile", "withfile"])
        lvgl, nofile, withfile = components

        self.assertEqual(withfile.source, "https://crates.io/crates/withfile/0.2.0")
        self.assertEqual(withfile.chosen, "MIT")
        self.assertEqual([t.label for t in withfile.texts], ["LICENSE-MIT"])

        self.assertEqual(nofile.licence, "MPL-2.0")
        self.assertEqual([t.label for t in nofile.texts], ["standard MPL-2.0 text"])
        self.assertIn("Copyright: A <a@x>; B", nofile.notes)

        self.assertEqual(lvgl.source, "https://example.org/sws (vendor/lvgl)")
        self.assertTrue(any("patches/lvgl/" in n for n in lvgl.notes))
        self.assertIn("Upstream: https://crates.io/crates/lvgl/0.6.2", lvgl.notes)

    def test_lvgl_sys_carries_the_notices_of_its_c_code(self):
        files = [
            ("vendor/lvgl/LICENCE.txt", "MIT, LVGL Kft"),
            ("vendor/lv_drivers/LICENSE", "MIT, drivers"),
            ("vendor/lvgl/src/misc/lv_tlsf.h", "/*\n** Copyright (c) 2006-2016, Matthew Conte\n*/\n"),
            ("vendor/lvgl/src/misc/lv_printf.c", "// \\author (c) Marco Paland\n// MIT\n"),
            ("vendor/lvgl/src/extra/libs/qrcode/qrcodegen.c", "/*\n * Copyright (c) Project Nayuki.\n */\n"),
            ("vendor/lvgl/src/font/lv_font_montserrat_14.c", "--font Montserrat-Medium.ttf --font FontAwesome5.woff"),
        ]
        package = self.package("lvgl-sys", "0.6.2", self.crate("vendor/lvgl-sys", files), "MIT", source=None)
        (component,) = lic.rust_components(self.metadata([package], []), {("lvgl-sys", "0.6.2")}, repo_root=self.root)
        labels = [t.label for t in component.texts]
        for expected in ("vendor/lvgl/src/misc/lv_tlsf.h (header)", "vendor/lvgl/src/misc/lv_printf.c (header)",
                         "vendor/lvgl/src/extra/libs/qrcode/qrcodegen.c (header)", "standard OFL-1.1 text"):
            self.assertIn(expected, labels)
        texts = "\n".join(t.text for t in component.texts)
        for holder in ("Matthew Conte", "Marco Paland", "Project Nayuki", "Montserrat Project Authors", "Fonticons"):
            self.assertIn(holder, texts)
        self.assertTrue(any("TLSF" in n for n in component.notes))

    def test_lvgl_sys_font_renamed_stops(self):
        files = [
            ("vendor/lvgl/LICENCE.txt", "MIT"),
            ("vendor/lv_drivers/LICENSE", "MIT"),
            ("vendor/lvgl/src/misc/lv_tlsf.h", "/* Copyright (c) A */"),
            ("vendor/lvgl/src/misc/lv_printf.c", "/* Copyright (c) B */"),
            ("vendor/lvgl/src/extra/libs/qrcode/qrcodegen.c", "/* Copyright (c) C */"),
            ("vendor/lvgl/src/font/lv_font_montserrat_14.c", "--font Montserrat-Medium.ttf only"),
        ]
        package = self.package("lvgl-sys", "0.6.2", self.crate("vendor/lvgl-sys", files), "MIT", source=None)
        with self.assertRaisesRegex(lic.NoticeError, "FontAwesome"):
            lic.rust_components(self.metadata([package], []), {("lvgl-sys", "0.6.2")}, repo_root=self.root)

    def test_missing_source_stops(self):
        manifest = str(self.root / "reg" / "gone" / "Cargo.toml")
        packages = [self.package("gone", "1.0.0", manifest, "MIT")]
        with self.assertRaisesRegex(lic.NoticeError, "cargo fetch --locked"):
            lic.rust_components(self.metadata(packages, []), {("gone", "1.0.0")}, repo_root=self.root)

    def test_workspace_member_with_another_licence_stops(self):
        packages = [self.package("hidden", "1.0.0", self.crate("ws/hidden"), "MIT", source=None)]
        with self.assertRaisesRegex(lic.NoticeError, "workspace member hidden"):
            lic.rust_components(self.metadata(packages, ["hidden 1.0.0"]), {("hidden", "1.0.0")}, repo_root=self.root)

    def test_registry_crate_with_the_sws_licence_is_not_skipped(self):
        licence = lic.SWS_LICENCE
        packages = [self.package("lookalike", "1.0.0", self.crate("reg/lookalike", [("LICENSE", "x")]), licence)]
        (component,) = lic.rust_components(self.metadata(packages, []), {("lookalike", "1.0.0")}, repo_root=self.root)
        self.assertIsNotNone(lic.licence_problem(component.name, component.licence, component.kind))

    def test_path_crate_with_the_sws_licence_outside_the_repository_is_not_skipped(self):
        with tempfile.TemporaryDirectory() as other:
            manifest = Path(other) / "Cargo.toml"
            manifest.write_text("[package]\n")
            packages = [self.package("elsewhere", "1.0.0", str(manifest), lic.SWS_LICENCE, source=None)]
            with self.assertRaisesRegex(lic.NoticeError, "outside the repository"):
                lic.rust_components(self.metadata(packages, []), {("elsewhere", "1.0.0")}, repo_root=self.root)

    def test_path_crate_with_the_sws_licence_inside_the_repository_is_skipped(self):
        packages = [self.package("tool", "1.0.0", self.crate("tools/tool"), lic.SWS_LICENCE, source=None)]
        self.assertEqual(lic.rust_components(self.metadata(packages, []), {("tool", "1.0.0")}, repo_root=self.root), [])

    def test_crate_without_licence_stops(self):
        packages = [self.package("anon", "1.0.0", self.crate("reg/anon"), None)]
        with self.assertRaisesRegex(lic.NoticeError, "declares no licence"):
            lic.rust_components(self.metadata(packages, []), {("anon", "1.0.0")}, repo_root=self.root)

    def test_crate_listed_by_tree_but_unknown_stops(self):
        with self.assertRaises(lic.NoticeError):
            lic.rust_components(self.metadata([], []), {("ghost", "1.0.0")}, repo_root=self.root)

    def test_parse_tree(self):
        out = (
            "serde v1.0.229\n"
            "hmi-web v2.28.0 (/home/x/sws/runtime/crates/hmi-web)\n"
            "asn1-rs-derive v0.6.0 (proc-macro)\n"
            "serde v1.0.229 (*)\n\n"
        )
        self.assertEqual(
            lic.parse_tree(out),
            [("serde", "1.0.229"), ("hmi-web", "2.28.0"), ("asn1-rs-derive", "0.6.0"), ("serde", "1.0.229")],
        )


class NpmTest(unittest.TestCase):
    def test_package_without_licence_file_stops(self):
        with tempfile.TemporaryDirectory() as tmp:
            listing = {"MIT": [{"name": "bare", "versions": ["1.0.0"], "paths": [tmp]}]}
            with self.assertRaisesRegex(lic.NoticeError, "no licence file"):
                lic.npm_components(listing)

    def test_header_exception_and_link(self):
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "qrcode.js").write_text("// Copyright (c) 2009 Kazuhiko Arase\n// MIT\nvar q;\n")
            listing = {"MIT": [{"name": "qrcode-generator", "versions": ["1.4.4"], "paths": [tmp]}]}
            (component,) = lic.npm_components(listing)
            self.assertEqual(component.source, "https://www.npmjs.com/package/qrcode-generator/v/1.4.4")
            self.assertEqual([t.label for t in component.texts], ["qrcode.js (header)", "standard MIT text"])
            self.assertIn("Kazuhiko Arase", component.texts[0].text)
            self.assertEqual(component.kind, "code")

    def test_font_packages_are_assets(self):
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "LICENSE").write_text("SIL Open Font License")
            listing = {"OFL-1.1": [{"name": "@fontsource/ibm-plex-sans", "versions": ["5.3.1"], "paths": [tmp]}]}
            (component,) = lic.npm_components(listing)
            self.assertEqual(component.kind, "asset")
            self.assertIsNone(lic.licence_problem(component.name, component.licence, component.kind))


class AssetsTest(unittest.TestCase):
    def test_icons_from_third_party(self):
        icons = lic.icon_components()
        names = [c.name for c in icons]
        self.assertEqual({c.kind for c in icons}, {"asset"})
        self.assertIn("Material Design Icons", names)
        self.assertEqual(len(names), len(list((REPO / "third-party").glob("*.md"))) - 2)

    def test_fonts_from_fonts_md(self):
        fonts = {c.name: c for c in lic.font_components()}
        dseg = next(c for n, c in fonts.items() if n.startswith("DSEG"))
        self.assertEqual(dseg.licence, "OFL-1.1")
        self.assertTrue(any("DSEG" in n for n in dseg.notes if n.startswith("Reserved")))
        for component in fonts.values():
            self.assertTrue(component.texts, component.name)
            self.assertEqual(component.kind, "asset")

    def test_firmware(self):
        component = lic.firmware_component()
        self.assertEqual(component.licence, lic.FIRMWARE_SPDX)
        self.assertIn("Realtek", component.texts[0].text)
        self.assertIsNone(lic.licence_problem(component.name, component.licence, component.kind))


class RenderTest(unittest.TestCase):
    def test_render_is_stable_and_has_a_bom(self):
        texts = [lic.TextRef("LICENSE", "MIT text"), lic.TextRef("COPY", "MIT  text")]
        groups = [[lic.Component("a", "1.0.0", "MIT OR Apache-2.0", "MIT", "https://crates.io/crates/a/1.0.0", texts)],
                  [], [], [], []]
        first = lic.render(groups)
        self.assertEqual(first, lic.render(groups))
        self.assertTrue(first.startswith(lic.BOM))
        self.assertIn("(used: MIT)", first)
        self.assertEqual(first.count("\n[L0001]\n"), 1)  # one text, written once
        self.assertNotIn("[L0002]", first)
        self.assertIn("I nomi, i marchi e le immagini di prodotto citati sono dei rispettivi", first)


if __name__ == "__main__":
    unittest.main(verbosity=1)
