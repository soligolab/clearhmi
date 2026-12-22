#!/usr/bin/env python3
"""Generate THIRD-PARTY-NOTICES.txt: the licences of everything ClearHMI ships from other authors.

One file for the four places ClearHMI reaches people (panel image, Tiny TY package,
cloud SPA, local IDE). It lives in `editor/public/`, so Vite copies it into
`dist/` and every installation serves it at `/THIRD-PARTY-NOTICES.txt`.

Inputs, all read from this machine (no network):

- Rust: `cargo metadata --offline --locked` for the crate sources, and
  `cargo tree -e normal --workspace` for the three shipped targets (x86_64,
  aarch64, armv7). ClearHMI's own workspace crates are left out. Crates replaced by
  `[patch.crates-io]` are modified copies: they link to the ClearHMI repository.
- npm: `pnpm licenses list --prod --json` in `editor/`, plus the small Vite
  runtime helpers that end up in the bundle.
- Assets: `third-party/*.md` (icons), `third-party/fonts.md` (fonts) and the
  Realtek firmware of the Tiny TY package.

For every component the file gives the licence (SPDX), the licence used when
there is a choice (OR), the source link and the licence texts. Identical texts
are written once. The output has no date and no version, so the same lock files
give the same bytes on every machine.

If a crate source is missing (a crate used only by a cross target, never
unpacked on this machine), the script stops: run `cargo fetch --locked` in
`runtime/` first. It never falls back to a generic text in that case,
because the result would change from machine to machine.

The same script is the licence guard (`scripts/check_licenze.sh`): every
component must have an allowed licence (`ALLOWED`, `ASSET_ONLY`,
`NAMED_EXCEPTIONS` below), and the committed file must be the one these
inputs give.

Usage:
    python3 -I scripts/licenze_terze_parti.py --scrivi     # write the file
    python3 -I scripts/licenze_terze_parti.py --controlla  # exit 1: a licence not allowed, or the file out of date
    python3 -I scripts/licenze_terze_parti.py --stdout     # print, write nothing
    python3 -I scripts/licenze_terze_parti.py --valuta 'MIT OR GPL-3.0-only' [--tipo asset] [--nome NAME]
                                                           # exit 1 if the guard refuses this licence
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import textwrap
import tomllib
from dataclasses import dataclass, field
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
RUNTIME = REPO / "runtime"
EDITOR = REPO / "editor"
THIRD_PARTY = REPO / "third-party"
GENERIC_TEXTS = THIRD_PARTY / "licenses"
OUTPUT = EDITOR / "public" / "THIRD-PARTY-NOTICES.txt"

# The targets ClearHMI ships: container x86_64, container aarch64, Tiny TY armv7.
TARGETS = (
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "armv7-unknown-linux-gnueabihf",
)

# A UTF-8 byte order mark: the file is served as a static file without a
# charset, and the BOM makes browsers read the accents of the header right.
BOM = "﻿"

# Licence preference when a package offers a choice (OR). Lower wins. An id
# not listed here comes after all of these. The licences the guard allows only
# for assets (CC0-1.0, OFL-1.1) come after every licence it allows for code:
# so a choice never picks an asset licence for code when the package offers an
# allowed one (a test checks it).
PREFERENCE = (
    "MIT",
    "MIT-0",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "0BSD",
    "ISC",
    "Zlib",
    "Unicode-3.0",
    "Unicode-DFS-2016",
    "BSL-1.0",
    "Unlicense",
    "CDLA-Permissive-2.0",
    "MPL-2.0",
    "CC0-1.0",
    "OFL-1.1",
)

# The file in third-party/licenses/ for an SPDX id, when it is not "<id>.txt".
GENERIC_ALIASES = {"CC0-1.0": "CC0.txt"}

# Licence files at the root of a package. A folder LICENSES/ counts too.
LICENCE_FILE = re.compile(r"^(licen[cs]e|copying|notice|copyright|unlicense)([-._ ].*)?$", re.I)
NOT_A_LICENCE = {".rs", ".toml", ".json", ".js", ".mjs", ".cjs", ".ts", ".py", ".sh", ".html", ".yml", ".yaml"}

# Licence texts of C code that a crate compiles in, which the crate root does
# not carry (paths relative to the crate root).
CRATE_EXTRA_TEXTS = {
    "lvgl-sys": ("vendor/lvgl/LICENCE.txt", "vendor/lv_drivers/LICENSE"),
    "sdl2-sys": ("SDL/LICENSE.txt",),
}

# Code by other authors inside a C library that a crate compiles in, whose
# licence is only in the header comment of a source file. LVGL: the TLSF
# allocator (LV_MEM_CUSTOM 0, BSD-3-Clause: binary copies must carry the
# notice), the printf of Marco Paland (LV_SPRINTF_CUSTOM 0, MIT) and the QR
# code generator of Project Nayuki (LV_USE_QRCODE 1, MIT). Paths relative to
# the crate root.
CRATE_HEADER_TEXTS = {
    "lvgl-sys": (
        "vendor/lvgl/src/misc/lv_tlsf.h",
        "vendor/lvgl/src/misc/lv_printf.c",
        "vendor/lvgl/src/extra/libs/qrcode/qrcodegen.c",
    ),
}

# Fonts that a C library compiles in as bitmaps. LVGL's built-in font
# (LV_FONT_MONTSERRAT_14 1) is Montserrat with Font Awesome 5 Free glyphs,
# both under OFL-1.1; LVGL's own LICENCE.txt does not name them. The file is
# checked to still name both fonts.
CRATE_FONT_TEXTS = {
    "lvgl-sys": (
        "vendor/lvgl/src/font/lv_font_montserrat_14.c",
        ("Montserrat", "FontAwesome"),
        "LVGL built-in font lv_font_montserrat_14 (Montserrat and Font Awesome 5 Free glyphs)\n"
        "Montserrat: Copyright 2011 The Montserrat Project Authors\n"
        "(https://github.com/JulietaUla/Montserrat)\n"
        "Font Awesome Free 5: Copyright (c) Fonticons, Inc. (https://fontawesome.com)\n"
        "Both fonts are licensed under the SIL Open Font License, Version 1.1.",
    ),
}

# A line for the entry of a crate whose C library holds code by other authors.
CRATE_NOTES = {
    "lvgl-sys": "Contains the LVGL C library, with code by other authors: the TLSF allocator "
    "(BSD-3-Clause), printf (MIT), the QR code generator (MIT) and the built-in font "
    "Montserrat with Font Awesome glyphs (OFL-1.1).",
}

# npm packages without a licence file: the notice is the header comment of
# this file of the package.
NPM_HEADER_TEXTS = {"qrcode-generator": "qrcode.js"}

# The Realtek Wi-Fi firmware of the Tiny TY package: a named exception, with
# its own licence (redistribution in binary form only).
FIRMWARE_DIR = REPO / "deploy" / "tiny-ty" / "firmware"
FIRMWARE_LICENCE = FIRMWARE_DIR / "LICENCE.rtlwifi_firmware.txt"
FIRMWARE_SPDX = "LicenseRef-Realtek-rtlwifi-firmware"
FIRMWARE_SOURCE = "https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git"

# The licence of ClearHMI's own crates (the workspace members, and path crates of
# this repository). They are left out of the notices and of the guard. A
# workspace member with another licence stops the script, because it would be
# third-party code hidden as ClearHMI's own.
SWS_LICENCE = "AGPL-3.0-only OR LicenseRef-SWS-Commercial"
RULE = "-" * 78
DOUBLE_RULE = "=" * 78


class NoticeError(Exception):
    """A problem the person must fix before the file can be generated."""


# ── SPDX expressions ──────────────────────────────────────────────────────────


@dataclass(frozen=True)
class Leaf:
    licence: str
    exception: str | None = None

    def ids(self) -> list[str]:
        return [self.licence]

    def render(self) -> str:
        return f"{self.licence} WITH {self.exception}" if self.exception else self.licence


@dataclass(frozen=True)
class Op:
    op: str  # "AND" or "OR"
    items: tuple

    def ids(self) -> list[str]:
        out: list[str] = []
        for item in self.items:
            out.extend(item.ids())
        return out

    def render(self) -> str:
        parts = []
        for item in self.items:
            text = item.render()
            if isinstance(item, Op) and item.op != self.op:
                text = f"({text})"
            parts.append(text)
        return f" {self.op} ".join(parts)


def tokenize(expression: str) -> list[str]:
    tokens = re.findall(r"\(|\)|/|[^\s()/]+", expression)
    out = []
    for token in tokens:
        upper = token.upper()
        if upper in ("AND", "OR", "WITH"):
            out.append(upper)
        elif token == "/":
            out.append("OR")  # "MIT/Apache-2.0", the old crates.io spelling
        else:
            out.append(token)
    return out


def parse_spdx(expression: str):
    """Parse an SPDX expression. Precedence: WITH, then AND, then OR."""
    tokens = tokenize(expression)
    if not tokens:
        raise NoticeError(f"empty licence expression: {expression!r}")
    pos = 0

    def peek():
        return tokens[pos] if pos < len(tokens) else None

    def take():
        nonlocal pos
        pos += 1
        return tokens[pos - 1]

    def parse_or():
        items = [parse_and()]
        while peek() == "OR":
            take()
            items.append(parse_and())
        return items[0] if len(items) == 1 else Op("OR", tuple(items))

    def parse_and():
        items = [parse_atom()]
        while peek() == "AND":
            take()
            items.append(parse_atom())
        return items[0] if len(items) == 1 else Op("AND", tuple(items))

    def parse_atom():
        token = peek()
        if token is None or token in ("AND", "OR", "WITH", ")"):
            raise NoticeError(f"bad licence expression: {expression!r}")
        if token == "(":
            take()
            node = parse_or()
            if peek() != ")":
                raise NoticeError(f"unbalanced parentheses: {expression!r}")
            take()
            return node
        take()
        if peek() == "WITH":
            take()
            exception = peek()
            if exception is None or exception in ("AND", "OR", "WITH", "(", ")"):
                raise NoticeError(f"WITH without an exception: {expression!r}")
            take()
            return Leaf(token, exception)
        return Leaf(token)

    node = parse_or()
    if peek() is not None:
        raise NoticeError(f"bad licence expression: {expression!r}")
    return node


def rank(licence: str) -> int:
    try:
        return PREFERENCE.index(licence)
    except ValueError:
        return len(PREFERENCE)


def choose(node):
    """Resolve every OR to its preferred branch. Returns (node, cost)."""
    if isinstance(node, Leaf):
        # An exception adds permissions; the plain licence is still preferred.
        return node, (rank(node.licence), 1 if node.exception else 0)
    if node.op == "AND":
        chosen = [choose(item) for item in node.items]
        cost = max(c for _, c in chosen)
        # No OR is left: flatten nested ANDs and write each licence once.
        leaves: list[Leaf] = []
        for item, _ in chosen:
            for leaf in item.items if isinstance(item, Op) else (item,):
                if leaf not in leaves:
                    leaves.append(leaf)
        return (leaves[0] if len(leaves) == 1 else Op("AND", tuple(leaves))), cost
    # OR: the branch whose worst licence is the best; ties keep the written order.
    best = min((choose(item) for item in node.items), key=lambda pair: pair[1])
    return best


def describe_licence(expression: str) -> tuple[str, str | None, list[str]]:
    """(expression as written, chosen licence or None, ids of the chosen licence)."""
    node = parse_spdx(expression)
    chosen, _ = choose(node)
    has_choice = "OR" in tokenize(expression)
    ids = chosen.ids()
    return expression, (chosen.render() if has_choice else None), ids


# ── Licence policy (the guard) ────────────────────────────────────────────────

# Allowed for every component: the permissive licences, and MPL-2.0 (copyleft
# per file: a change to an MPL file must be published; the notices give the
# source link of each MPL crate). Decided by the maintainer on 17-12-2026.
ALLOWED = frozenset({
    "MIT",
    "MIT-0",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "0BSD",
    "ISC",
    "Zlib",
    "Unicode-3.0",
    "Unicode-DFS-2016",
    "BSL-1.0",
    "Unlicense",
    "CDLA-Permissive-2.0",
    "MPL-2.0",
})

# Allowed only for assets (fonts, icons, images): font and content licences.
# CC0 is here because it gives no patent licence, so it is not a code licence.
ASSET_ONLY = frozenset({
    "OFL-1.1",
    "CC0-1.0",
    "CC-BY-4.0",
    "Bitstream-Vera",
})

# Licence exceptions (SPDX `WITH`) that only add permissions.
ALLOWED_EXCEPTIONS = frozenset({"LLVM-exception"})

# npm packages that are fonts, not code: they are assets for the guard.
NPM_ASSET_PREFIXES = ("@fontsource/",)

# Components allowed by name with a licence that is not in the lists above:
# (component name, exact licence expression) -> why.
NAMED_EXCEPTIONS = {
    ("Realtek rtlwifi firmware", "LicenseRef-Realtek-rtlwifi-firmware"):
        "binary-only redistribution licence; Tiny TY package only, unmodified",
}

KINDS = ("code", "asset", "firmware")


def node_allowed(node, asset: bool) -> bool:
    """True if this SPDX node is allowed: AND needs every part, OR needs one."""
    if isinstance(node, Leaf):
        ok = node.licence in ALLOWED or (asset and node.licence in ASSET_ONLY)
        return ok and (node.exception is None or node.exception in ALLOWED_EXCEPTIONS)
    results = [node_allowed(item, asset) for item in node.items]
    return all(results) if node.op == "AND" else any(results)


def licence_problem(name: str, expression: str, kind: str = "code") -> str | None:
    """Why the guard refuses this licence, or None if it is allowed.

    GPL, AGPL, LGPL and every licence not listed pass only inside an OR with an
    allowed licence. The licence the notices say ClearHMI uses (`used:`) must be an
    allowed one too.
    """
    if kind not in KINDS:
        raise ValueError(f"unknown component kind {kind!r}")
    if (name, expression) in NAMED_EXCEPTIONS:
        return None
    try:
        node = parse_spdx(expression)
    except NoticeError:
        return f"{expression!r} is not an SPDX expression: declare one, or add a named exception"
    asset = kind == "asset"
    if not node_allowed(node, asset):
        refused = [leaf for leaf in leaves(node) if not node_allowed(leaf, asset)]
        names = sorted({leaf.render() for leaf in refused})
        only_assets = sorted({leaf.licence for leaf in refused if leaf.licence in ASSET_ONLY})
        where = f" ({', '.join(only_assets)}: assets only)" if only_assets else ""
        return f"{expression} is not allowed: {', '.join(names)}{where}"
    chosen, _ = choose(node)
    if not node_allowed(chosen, asset):
        return f"{expression}: the notices would use {chosen.render()}, which is not allowed; fix PREFERENCE"
    return None


def leaves(node) -> list[Leaf]:
    if isinstance(node, Leaf):
        return [node]
    out: list[Leaf] = []
    for item in node.items:
        out.extend(leaves(item))
    return out


# ── Texts ─────────────────────────────────────────────────────────────────────


def read_text(path: Path) -> str:
    data = path.read_bytes()
    try:
        text = data.decode("utf-8-sig")
    except UnicodeDecodeError:
        text = data.decode("latin-1")
    return normalize(text)


def normalize(text: str) -> str:
    """LF line ends, no trailing spaces, no blank lines at the ends."""
    text = text.replace("\r\n", "\n").replace("\r", "\n").replace("\f", "")
    lines = [line.rstrip() for line in text.split("\n")]
    while lines and not lines[0]:
        lines.pop(0)
    while lines and not lines[-1]:
        lines.pop()
    return "\n".join(lines)


def licence_files(root: Path) -> list[Path]:
    """The licence files at the root of a package and in its LICENSES/ folder."""
    found: list[Path] = []
    for entry in sorted(root.iterdir(), key=lambda p: p.name):
        if entry.is_file() and LICENCE_FILE.match(entry.name) and entry.suffix.lower() not in NOT_A_LICENCE:
            found.append(entry)
        elif entry.is_dir() and entry.name.lower() in ("licenses", "licences"):
            found.extend(sorted((p for p in entry.iterdir() if p.is_file()), key=lambda p: p.name))
    return found


def generic_text(licence: str, texts_dir: Path | None = None) -> str:
    """The standard text of a licence, from third-party/licenses/.

    A file there may end with a note for ClearHMI developers after a line `---`:
    the note is not part of the licence and stays out of the notices.
    """
    path = (texts_dir or GENERIC_TEXTS) / GENERIC_ALIASES.get(licence, f"{licence}.txt")
    if not path.is_file():
        raise NoticeError(
            f"no standard text for {licence}: add third-party/licenses/{path.name} "
            "(the package has no licence file of its own)"
        )
    return generic_text_file(path)


def generic_text_file(path: Path) -> str:
    """A file of third-party/licenses/ without its trailing note for ClearHMI developers."""
    lines = read_text(path).split("\n")
    if "---" in lines:
        lines = lines[: lines.index("---")]
    return normalize("\n".join(lines))


C_COMMENT = re.compile(r"/\*.*?\*/|(?:^[ \t]*//[^\n]*(?:\n|$))+", re.S | re.M)
C_COMMENT_MARK = re.compile(r"^\s*(?:/\*+|\*+/|//+|\*+)")


def c_licence_comment(path: Path) -> str:
    """The first comment of a C file that holds a copyright notice, without the comment marks."""
    for match in C_COMMENT.finditer(read_text(path)):
        block = match.group(0)
        if not re.search(r"copyright|\(c\)", block, re.I):
            continue
        lines = []
        for line in block.split("\n"):
            line = C_COMMENT_MARK.sub("", line).removesuffix("*/").rstrip()
            lines.append("" if set(line.strip()) <= {"*", "/"} else line)
        return normalize(textwrap.dedent("\n".join(lines)))
    raise NoticeError(f"{path.name}: no copyright comment found (exception in this script)")


@dataclass
class TextRef:
    label: str  # file name in the package, or "standard <id> text"
    text: str


@dataclass
class Component:
    name: str
    version: str | None
    licence: str
    chosen: str | None
    source: str | None
    texts: list[TextRef]
    notes: list[str] = field(default_factory=list)
    kind: str = "code"  # "code", "asset" or "firmware": what the licence guard allows


class TextTable:
    """Identical texts get one number and are written once.

    Two texts that differ only in spaces and line breaks count as identical:
    the first one met is written.
    """

    def __init__(self) -> None:
        self.ids: dict[str, int] = {}
        self.order: list[str] = []

    def ref(self, text: str) -> str:
        key = " ".join(text.split())
        if key not in self.ids:
            self.order.append(text)
            self.ids[key] = len(self.order)
        return self.label(self.ids[key])

    @staticmethod
    def label(number: int) -> str:
        return f"[L{number:04d}]"


# ── Rust ──────────────────────────────────────────────────────────────────────


def run(cmd: list[str], cwd: Path, hint: str) -> str:
    env = dict(os.environ, CARGO_TERM_COLOR="never", NO_COLOR="1")
    try:
        result = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True, check=False)
    except FileNotFoundError as exc:
        raise NoticeError(f"{cmd[0]} not found: {hint}") from exc
    if result.returncode != 0:
        tail = "\n".join(result.stderr.strip().splitlines()[-6:])
        raise NoticeError(f"{' '.join(cmd)} failed in {cwd.relative_to(REPO)}:\n{tail}\n→ {hint}")
    return result.stdout


CARGO_HINT = "run `cargo fetch --locked` in runtime/ (it downloads the crates of every target)"


def cargo_metadata() -> dict:
    out = run(
        ["cargo", "metadata", "--offline", "--locked", "--format-version", "1"],
        RUNTIME,
        CARGO_HINT,
    )
    return json.loads(out)


def cargo_tree(target: str) -> list[tuple[str, str]]:
    out = run(
        [
            "cargo", "tree", "--offline", "--locked", "-e", "normal", "--workspace",
            "--target", target, "--prefix", "none", "--format", "{p}",
        ],
        RUNTIME,
        CARGO_HINT,
    )
    return parse_tree(out)


TREE_LINE = re.compile(r"^([A-Za-z0-9_.+-]+) v([^\s]+)")


def parse_tree(out: str) -> list[tuple[str, str]]:
    found = []
    for line in out.splitlines():
        match = TREE_LINE.match(line.strip())
        if match:
            found.append((match.group(1), match.group(2)))
    return found


def crates_io_link(name: str, version: str) -> str:
    return f"https://crates.io/crates/{name}/{version}"


def patches_dir_for(name: str, patches_root: Path) -> str | None:
    """patches/<dir> for a vendored crate: the dir named like the crate or its prefix."""
    if not patches_root.is_dir():
        return None
    best = None
    for entry in sorted(patches_root.iterdir()):
        if entry.is_dir() and (name == entry.name or name.startswith(entry.name + "-")):
            if best is None or len(entry.name) > len(best):
                best = entry.name
    return best


def workspace_repository(metadata: dict) -> str | None:
    """`[workspace.package] repository` of the workspace manifest (members do not inherit it in metadata)."""
    manifest = Path(metadata["workspace_root"]) / "Cargo.toml"
    if not manifest.is_file():
        return None
    with manifest.open("rb") as handle:
        data = tomllib.load(handle)
    repository = (data.get("workspace") or {}).get("package", {}).get("repository")
    return repository.rstrip("/") if repository else None


def rust_components(
    metadata: dict,
    shipped: set[tuple[str, str]],
    repo_root: Path = REPO,
) -> list[Component]:
    members = set(metadata["workspace_members"])
    resolved = {node["id"] for node in (metadata.get("resolve") or {}).get("nodes", [])}
    by_key: dict[tuple[str, str], list[dict]] = {}
    for package in metadata["packages"]:
        if resolved and package["id"] not in resolved:
            continue
        by_key.setdefault((package["name"], package["version"]), []).append(package)

    repository = workspace_repository(metadata)

    components = []
    for key in sorted(shipped):
        candidates = by_key.get(key)
        if not candidates:
            raise NoticeError(f"cargo tree lists {key[0]} {key[1]}, cargo metadata does not: {CARGO_HINT}")
        if len(candidates) > 1:
            raise NoticeError(f"{key[0]} {key[1]} comes from two sources; the notices cannot tell which one ships")
        package = candidates[0]
        if package["id"] in members:
            if package.get("license") != SWS_LICENCE:
                raise NoticeError(
                    f"workspace member {key[0]} declares {package.get('license')!r}, not {SWS_LICENCE!r}: "
                    "ClearHMI's own crates carry ClearHMI's licence; third-party code is not a workspace member"
                )
            continue
        if package.get("license") == SWS_LICENCE and package.get("source") is None \
                and inside(Path(package["manifest_path"]), repo_root):
            continue  # ClearHMI's own code outside the workspace (a path crate of this repository)
        components.append(rust_component(package, repository, repo_root))
    return components


def inside(path: Path, root: Path) -> bool:
    return path.resolve().is_relative_to(root.resolve())


def rust_component(package: dict, repository: str | None, repo_root: Path) -> Component:
    name, version = package["name"], package["version"]
    manifest = Path(package["manifest_path"])
    root = manifest.parent
    if not manifest.is_file():
        raise NoticeError(f"the source of {name} {version} is missing ({root}): {CARGO_HINT}")

    licence = package.get("license")
    licence_file = package.get("license_file")
    if not licence and not licence_file:
        raise NoticeError(f"{name} {version} declares no licence: add an exception in this script")

    source = package.get("source")
    notes: list[str] = []
    if source is None:
        # A path crate outside the workspace: a vendored copy, changed by ClearHMI.
        try:
            relative = root.resolve().relative_to(repo_root.resolve()).as_posix()
        except ValueError as exc:
            raise NoticeError(f"{name} {version} is a path crate outside the repository: {root}") from exc
        if not repository:
            raise NoticeError("no `repository` in the workspace manifest: the vendored crates need it")
        link = f"{repository} ({relative})"
        patches = patches_dir_for(name, repo_root / "patches")
        if patches:
            notes.append(f"Modified by ClearHMI: the changes are in patches/{patches}/ of the same repository.")
        else:
            notes.append("Copy kept in the ClearHMI repository.")
        notes.append(f"Upstream: {crates_io_link(name, version)}")
    elif source.startswith(("registry+https://github.com/rust-lang/crates.io-index", "sparse+https://index.crates.io/")):
        link = crates_io_link(name, version)
    elif source.startswith("git+"):
        url, _, commit = source[len("git+"):].partition("#")
        link = f"{url.split('?')[0]} (commit {commit})" if commit else url
    else:
        raise NoticeError(f"{name} {version} comes from an unknown registry: {source}")

    files = licence_files(root)
    if licence_file:
        declared = (root / licence_file).resolve()
        if not declared.is_file():
            raise NoticeError(f"{name} {version}: license-file {licence_file} is missing: {CARGO_HINT}")
        if declared not in [f.resolve() for f in files]:
            files.append(declared)

    texts = [TextRef(path.relative_to(root).as_posix() if path.is_relative_to(root) else path.name, read_text(path))
             for path in files]
    for extra in CRATE_EXTRA_TEXTS.get(name, ()):
        path = root / extra
        if not path.is_file():
            raise NoticeError(f"{name} {version}: the licence text {extra} is missing (exception in this script)")
        texts.append(TextRef(extra, read_text(path)))
    for extra in CRATE_HEADER_TEXTS.get(name, ()):
        path = root / extra
        if not path.is_file():
            raise NoticeError(f"{name} {version}: the source file {extra} is missing (exception in this script)")
        texts.append(TextRef(f"{extra} (header)", c_licence_comment(path)))
    if name in CRATE_FONT_TEXTS:
        extra, marks, notice = CRATE_FONT_TEXTS[name]
        path = root / extra
        if not path.is_file():
            raise NoticeError(f"{name} {version}: the font file {extra} is missing (exception in this script)")
        content = path.read_text(encoding="utf-8", errors="replace")
        absent = [mark for mark in marks if mark not in content]
        if absent:
            raise NoticeError(f"{name} {version}: {extra} no longer names {', '.join(absent)}: update this script")
        texts.append(TextRef(f"{extra} (built-in font)", notice))
        texts.append(TextRef("standard OFL-1.1 text", generic_text("OFL-1.1")))

    if licence:
        expression, chosen, ids = describe_licence(licence)
    else:
        expression, chosen, ids = f"see {licence_file}", None, []

    if not files:
        # No licence file in the package: the standard text of the licence
        # used, and the authors as copyright holders.
        for spdx in dict.fromkeys(ids):
            texts.append(TextRef(f"standard {spdx} text", generic_text(spdx)))
        authors = [a for a in package.get("authors") or [] if a]
        notes.insert(0, "Copyright: " + ("; ".join(authors) if authors else f"the authors of {name}"))

    if name in CRATE_NOTES:
        notes.append(CRATE_NOTES[name])
    return Component(name, version, expression, chosen, link, texts, notes)


# ── npm ───────────────────────────────────────────────────────────────────────

PNPM_HINT = "run `pnpm install --frozen-lockfile` in editor/"


def pnpm_licences() -> dict:
    return json.loads(run(["pnpm", "licenses", "list", "--prod", "--json"], EDITOR, PNPM_HINT))


def npm_link(name: str, version: str) -> str:
    return f"https://www.npmjs.com/package/{name}/v/{version}"


def header_comment(path: Path) -> str:
    """The leading `//` comment block of a JavaScript file, without the slashes."""
    lines = []
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        stripped = line.strip()
        if not stripped.startswith("//"):
            break
        content = stripped[2:]
        lines.append("" if set(content.strip()) <= {"-"} else content.removeprefix(" "))
    return normalize("\n".join(lines))


def npm_components(listing: dict) -> list[Component]:
    components = []
    for licence, packages in listing.items():
        for package in packages:
            versions = package.get("versions") or []
            paths = package.get("paths") or []
            if len(versions) != len(paths):
                raise NoticeError(f"pnpm licenses: {package['name']} has {len(versions)} versions and {len(paths)} paths")
            for version, path in zip(versions, paths):
                components.append(npm_component(package, licence, version, Path(path)))
    components.sort(key=lambda c: (c.name, c.version or ""))
    return components


def npm_component(package: dict, licence: str, version: str, root: Path) -> Component:
    name = package["name"]
    if not root.is_dir():
        raise NoticeError(f"{name} {version} is not in node_modules ({root}): {PNPM_HINT}")
    files = licence_files(root)
    texts = [TextRef(f.relative_to(root).as_posix(), read_text(f)) for f in files]
    expression, chosen, ids = describe_licence(licence)
    notes: list[str] = []
    if not files:
        header_file = NPM_HEADER_TEXTS.get(name)
        if header_file is None:
            raise NoticeError(f"{name} {version} has no licence file: add an exception in this script")
        texts.append(TextRef(f"{header_file} (header)", header_comment(root / header_file)))
        for spdx in dict.fromkeys(ids):
            texts.append(TextRef(f"standard {spdx} text", generic_text(spdx)))
    kind = "asset" if name.startswith(NPM_ASSET_PREFIXES) else "code"
    return Component(name, version, expression, chosen, npm_link(name, version), texts, notes, kind)


def vite_component(editor: Path = EDITOR) -> Component:
    """Vite puts a few helpers of its own (module preload) into the bundle."""
    root = editor / "node_modules" / "vite"
    manifest = root / "package.json"
    if not manifest.is_file():
        raise NoticeError(f"vite is not in node_modules: {PNPM_HINT}")
    version = json.loads(manifest.read_text(encoding="utf-8"))["version"]
    full = read_text(root / "LICENSE.md")
    start = full.find("MIT License")
    end = full.find("# Licenses of bundled dependencies")
    if start < 0 or end < 0 or end < start:
        raise NoticeError("vite/LICENSE.md changed shape: update vite_component() in this script")
    text = normalize(full[start:end])
    return Component(
        "vite", version, "MIT", None, npm_link("vite", version),
        [TextRef("LICENSE.md (Vite core licence)", text)],
        ["Build tool: only its small runtime helpers (module preload) are in the bundle."],
    )


# ── Assets ────────────────────────────────────────────────────────────────────


def md_table(text: str) -> dict[str, str]:
    """The `| Field | Value |` table of a third-party/<library>.md file."""
    fields = {}
    for line in text.splitlines():
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if len(cells) == 2 and cells[0] and not set(cells[0]) <= {"-", ":"} and cells[0] != "Field":
            fields[cells[0]] = cells[1]
    return fields


def md_section(text: str, title: str) -> str:
    match = re.search(rf"^## {re.escape(title)}\s*$(.*?)(?=^## |\Z)", text, re.M | re.S)
    return match.group(1).strip() if match else ""


def strip_md(text: str) -> str:
    text = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", text)
    return text.replace("`", "").replace("**", "")


def icon_components(third_party: Path = THIRD_PARTY) -> list[Component]:
    components = []
    for md in sorted(third_party.glob("*.md")):
        if md.name in ("README.md", "fonts.md"):
            continue
        text = md.read_text(encoding="utf-8")
        fields = md_table(text)
        missing = [k for k in ("Project", "Repository", "SPDX identifier", "License file") if k not in fields]
        if missing:
            raise NoticeError(f"third-party/{md.name}: the table lacks {', '.join(missing)}")
        spdx = fields["SPDX identifier"].strip("`")
        link = re.search(r"\(([^)]+)\)", fields["License file"])
        if not link:
            raise NoticeError(f"third-party/{md.name}: «License file» is not a link")
        licence_path = (md.parent / link.group(1)).resolve()
        if not licence_path.is_file():
            raise NoticeError(f"third-party/{md.name}: {link.group(1)} does not exist")
        copyright_notice = strip_md(" ".join(md_section(text, "Copyright notice").split()))
        holder = copyright_notice or f"{strip_md(fields.get('Maintainer', fields['Project']))}"
        where = re.search(r"`([^`]+)`", md_section(text, "Files included in ClearHMI"))
        notes = [f"Copyright: {holder}"]
        if where:
            notes.append(f"In ClearHMI: {where.group(1)}")
        components.append(Component(
            strip_md(fields["Project"]), None, spdx, None, strip_md(fields["Repository"]),
            [TextRef(f"standard {spdx} text", generic_text_file(licence_path))], notes, "asset",
        ))
    return components


def font_components(third_party: Path = THIRD_PARTY, repo_root: Path = REPO) -> list[Component]:
    text = (third_party / "fonts.md").read_text(encoding="utf-8")
    dirs = (repo_root / "editor/public/fonts", repo_root / "runtime/crates/hmi-lvgl-viewer/assets/fonts")
    components = []
    in_table = False
    for line in text.splitlines():
        if line.startswith("| Font |"):
            in_table = True
            continue
        if not in_table:
            continue
        if not line.startswith("|"):
            break
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if set(cells[0]) <= {"-", ":"}:
            continue
        if len(cells) != 6:
            raise NoticeError(f"third-party/fonts.md: a table row has {len(cells)} columns, not 6: {line}")
        name, licence_cell, rfn, browser, panel, texts_cell = cells
        spdx_match = re.search(r"`([^`]+)`", licence_cell)
        if not spdx_match:
            raise NoticeError(f"third-party/fonts.md: no SPDX id for {name}")
        refs = []
        for token in re.findall(r"`([^`]+)`", texts_cell):
            if "/" in token or "<" in token or not token.endswith(".txt"):
                continue
            path = next((d / token for d in dirs if (d / token).is_file()), None)
            if path is None:
                raise NoticeError(f"third-party/fonts.md: the licence text {token} of {name} is missing")
            refs.append(TextRef(token, read_text(path)))
        if not refs:
            raise NoticeError(f"third-party/fonts.md: {name} has no licence text")
        notes = []
        if not rfn.lower().startswith("none"):
            notes.append(f"Reserved Font Name: {strip_md(rfn)}")
        notes.append(f"In ClearHMI: browser {strip_md(browser)}; panel {strip_md(panel)}")
        components.append(Component(strip_md(name), None, spdx_match.group(1), None, None, refs, notes, "asset"))
    if not components:
        raise NoticeError("third-party/fonts.md: the font table is missing")
    return components


def firmware_component(firmware_dir: Path = FIRMWARE_DIR) -> Component:
    licence = firmware_dir / FIRMWARE_LICENCE.name
    if not licence.is_file():
        raise NoticeError(f"the firmware licence is missing: {licence.relative_to(REPO)}")
    blobs = sorted(p.name for p in (firmware_dir / "rtlwifi").glob("*.bin"))
    return Component(
        "Realtek rtlwifi firmware", None, FIRMWARE_SPDX, None, FIRMWARE_SOURCE,
        [TextRef(licence.name, read_text(licence))],
        [
            "Tiny TY package only. Redistributed unmodified, in binary form.",
            "Files: " + ", ".join(f"rtlwifi/{b}" for b in blobs),
        ],
        "firmware",
    )


# ── Output ────────────────────────────────────────────────────────────────────

HEADER = """\
ClearHMI — Licenze dei componenti di terze parti
ClearHMI — Third-party licences
{double}

IT  ClearHMI ha una doppia licenza: AGPL-3.0-only oppure una licenza commerciale
    (LICENSE e LICENSING.md, {repo}).
    ClearHMI contiene anche componenti di altri autori. Ogni componente ha la sua
    licenza. Questo file elenca i componenti: le librerie Rust dei programmi,
    i pacchetti npm dell'interfaccia web, i font, le icone e il firmware.
    Per ogni componente dà la licenza, il link al sorgente e il testo della
    licenza. Il testo è uno solo quando più componenti hanno lo stesso testo.
    I testi delle licenze sono in inglese, come gli originali.
    Con una scelta («MIT OR Apache-2.0») ClearHMI usa la licenza scritta dopo «used:».
    I nomi, i marchi e le immagini di prodotto citati sono dei rispettivi
    titolari.
    Questo file si genera con scripts/licenze_terze_parti.py. Non modificarlo
    a mano.

EN  ClearHMI is dual licensed: AGPL-3.0-only or a commercial licence (LICENSE and
    LICENSING.md, {repo}).
    ClearHMI also contains components by other authors, each under its own
    licence. This file lists them: the Rust libraries of the programs, the
    npm packages of the web interface, the fonts, the icons and the firmware.
    For each component it gives the licence, a link to the source and the
    licence text. A text shared by several components is written once.
    When a component offers a choice («MIT OR Apache-2.0»), ClearHMI uses the
    licence after «used:».
    The names, trademarks and product images mentioned belong to their
    respective owners.
    This file is generated by scripts/licenze_terze_parti.py. Do not edit it
    by hand.

Contents
  1. Rust crates
  2. npm packages
  3. Fonts
  4. Icons and images
  5. Firmware
  6. Not listed in this file
  7. Licence texts
"""

SECTIONS = (
    (
        "1. Rust crates",
        "Compiled into the ClearHMI programs (sws-runtime, sws-lvgl-viewer and the\n"
        "others of the workspace) for Linux x86_64, aarch64 and armv7.",
    ),
    (
        "2. npm packages",
        "Bundled into the web interface (IDE and viewer) that every ClearHMI\n"
        "installation and the cloud serve to the browser.",
    ),
    ("3. Fonts", "Served to the browser and installed on the panel."),
    ("4. Icons and images", "The image catalogue of the IDE."),
    ("5. Firmware", "Added by the installer of the Tiny TY package."),
)

NOT_LISTED = """\
- The operating system of the panel image (Ubuntu packages, Python and the
  DejaVu fonts of the panel among them): each package keeps its licence in
  /usr/share/doc/<package>/copyright inside the image.
- RestrictedPython (ZPL-2.1), installed as a Python wheel in the panel image
  and in the Tiny TY package: its licence is in the .dist-info folder of the
  wheel.
- The operating system of the Tiny TY panel: it comes with the device, not
  with ClearHMI.
"""


def wrap(text: str, indent: int) -> str:
    """One field of an entry: 4 spaces in, continuation lines further in."""
    return textwrap.fill(
        text, width=78, initial_indent="    ", subsequent_indent=" " * indent,
        break_long_words=False, break_on_hyphens=False,
    )


def render_component(component: Component, table: TextTable) -> str:
    title = f"{component.name} {component.version}" if component.version else component.name
    licence = component.licence
    if component.chosen and component.chosen != component.licence:
        licence = f"{licence}  (used: {component.chosen})"
    lines = [title, wrap(f"Licence: {licence}", 13)]
    if component.source:
        lines.append(f"    Source:  {component.source}")
    for note in component.notes:
        lines.append(wrap(note, 8))
    refs = [f"{table.ref(t.text)} {t.label}" for t in component.texts if t.text]
    if refs:
        lines.append("    Texts:   " + refs[0])
        lines.extend(f"             {r}" for r in refs[1:])
    return "\n".join(lines)


def render(groups: list[list[Component]]) -> str:
    table = TextTable()
    repo = workspace_repository({"workspace_root": str(REPO / "runtime")}) or ""
    parts = [HEADER.format(double=DOUBLE_RULE, repo=repo)]
    for (title, intro), components in zip(SECTIONS, groups):
        parts.append(f"\n{DOUBLE_RULE}\n{title} ({len(components)})\n{DOUBLE_RULE}\n\n{intro}\n")
        for component in components:
            parts.append("\n" + render_component(component, table) + "\n")
    parts.append(f"\n{DOUBLE_RULE}\n6. Not listed in this file\n{DOUBLE_RULE}\n\n{NOT_LISTED}")
    parts.append(f"\n{DOUBLE_RULE}\n7. Licence texts ({len(table.order)})\n{DOUBLE_RULE}\n")
    for number, text in enumerate(table.order, start=1):
        parts.append(f"\n{RULE}\n{table.label(number)}\n{RULE}\n\n{text}\n")
    return BOM + "".join(parts)


def collect() -> list[list[Component]]:
    """The components, in the order of the SECTIONS."""
    metadata = cargo_metadata()
    shipped: set[tuple[str, str]] = set()
    for target in TARGETS:
        shipped.update(cargo_tree(target))
    rust = rust_components(metadata, shipped)
    npm = npm_components(pnpm_licences()) + [vite_component()]
    npm.sort(key=lambda c: (c.name, c.version or ""))
    return [rust, npm, font_components(), icon_components(), [firmware_component()]]


def generate() -> str:
    return render(collect())


def licence_problems(groups: list[list[Component]]) -> list[str]:
    """One line for every component whose licence the guard refuses."""
    problems = []
    for components in groups:
        for component in components:
            problem = licence_problem(component.name, component.licence, component.kind)
            if problem:
                title = f"{component.name} {component.version}" if component.version else component.name
                problems.append(f"{title} ({component.kind}): {problem}")
    return problems


def report_problems(problems: list[str]) -> None:
    print(f"{len(problems)} component(s) with a licence the guard does not allow:", file=sys.stderr)
    for line in problems:
        print(f"  - {line}", file=sys.stderr)
    print(
        "→ replace the dependency, or (after a decision of the maintainer) add the licence to\n"
        "  ALLOWED / ASSET_ONLY or a named exception in scripts/licenze_terze_parti.py",
        file=sys.stderr,
    )


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--scrivi", action="store_true", help="write the notices file")
    mode.add_argument("--controlla", action="store_true", help="exit 1 if a licence is not allowed or the notices file is out of date")
    mode.add_argument("--stdout", action="store_true", help="print the notices, write nothing")
    mode.add_argument("--valuta", metavar="EXPR", help="exit 1 if the guard refuses this licence expression")
    parser.add_argument("--uscita", type=Path, default=OUTPUT, help="the notices file (default: %(default)s)")
    parser.add_argument("--tipo", choices=KINDS, default="code", help="with --valuta: the component kind")
    parser.add_argument("--nome", default="", help="with --valuta: the component name (named exceptions)")
    args = parser.parse_args(argv)

    if args.valuta is not None:
        problem = licence_problem(args.nome, args.valuta, args.tipo)
        if problem:
            print(f"refused: {problem}")
            return 1
        print(f"allowed: {args.valuta}")
        return 0

    try:
        groups = collect()
        content = render(groups)
    except NoticeError as exc:
        print(f"licenze_terze_parti: {exc}", file=sys.stderr)
        return 2

    problems = licence_problems(groups)
    data = content.encode("utf-8")
    if args.stdout:
        sys.stdout.buffer.write(data)
        return 0
    shown = args.uscita.relative_to(REPO) if args.uscita.is_relative_to(REPO) else args.uscita
    if args.scrivi:
        args.uscita.write_bytes(data)
        print(f"{shown}: {len(data)} bytes")
        if problems:
            report_problems(problems)
            return 1
        return 0

    failed = False
    if problems:
        report_problems(problems)
        failed = True
    current = args.uscita.read_bytes() if args.uscita.is_file() else b""
    if current != data:
        print(
            f"{shown} is out of date (Cargo.lock, pnpm-lock.yaml or third-party/ changed, or the file was edited).\n"
            "→ run: (cd runtime && cargo fetch --locked) && python3 -I scripts/licenze_terze_parti.py --scrivi",
            file=sys.stderr,
        )
        failed = True
    if failed:
        return 1
    count = sum(len(components) for components in groups)
    print(f"{count} components, every licence allowed; the notices file is up to date")
    return 0


if __name__ == "__main__":
    sys.exit(main())
