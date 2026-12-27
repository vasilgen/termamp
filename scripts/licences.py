#!/usr/bin/env python3
"""Writes THIRD-PARTY-LICENSES.txt: whose work is in the programs people download, and under
which licences. It goes into every download. Run it again when the crates change:

    scripts/licences.py

The licences come out of the crates themselves, and the credits out of the README. It stops
at a crate without a licence file: look up its copyright line, and add it to NO_FILE.
"""
import json
import re
import subprocess
import sys
import textwrap
from pathlib import Path

ROOT = Path(__file__).parent.parent
# The systems we make each program for. A new download goes here too.
MAC_AND_WINDOWS = ["aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-pc-windows-msvc"]
LINUX = ["aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu"]
PROGRAMS = {"termamp": MAC_AND_WINDOWS + LINUX, "termamp-desktop": MAC_AND_WINDOWS}

FONTS = {
    "Jersey 15 (a font)": "crates/ui/assets/title-font-OFL.txt",
    "JetBrains Mono (a font)": "crates/desktop/assets/JetBrainsMono-OFL.txt",
    "JuliaMono (a font)": "crates/desktop/assets/symbols-OFL.txt",
}
# Crates that come without a licence file, and the copyright line in their repository (for
# dispatch, which has none there either, its author).
NO_FILE = {
    "base64-simd|vsimd": "Copyright (c) 2021 Nugine",
    "block2|dispatch2|objc-sys|objc2.*": "Copyright (c) Steven Sheldon\nCopyright (c) Mads Marquart",
    "dasp_sample": "Copyright (c) 2016 RustAudio Developers",
    "dispatch": "Copyright (c) Steven Sheldon",
    "harfrust": "Copyright (c) HarfBuzz developers\nCopyright (c) 2020 Yevhenii Reizner",
    "icy_sixel": "Copyright (c) 2025 Mike Krüger",
    "quantette": "Copyright (c) 2023 Ian Manske",
    "symphonia.*": "Copyright (c) 2019-2024 The Project Symphonia Developers",
}

LICENCE_FILE = re.compile(r"(un)?licen[cs]e|copying|copyright|notice", re.I)
# Many crates let you choose a licence: we take the MIT one, or else the Apache one.
CHOICES = re.compile(r"MIT|APACHE|0BSD|BOOST|BSL|CC0|GPL|UNLICENSE|ZLIB", re.I)


def cargo(*arguments):
    run = subprocess.run(["cargo", *arguments, "--locked"], cwd=ROOT, stdout=subprocess.PIPE, check=True)
    return run.stdout.decode()


def crates():
    """The crates in the programs. Not the ones that only help to build or test them."""
    used = set()
    for program, systems in PROGRAMS.items():
        targets = [word for system in systems for word in ("--target", system)]
        tree = cargo("tree", "-p", program, "-e", "normal,no-proc-macro", "--prefix", "none", *targets)
        used |= set(re.findall(r"^(\S+) v(\S+)", tree, re.M))
    everything = json.loads(cargo("metadata", "--format-version", "1"))["packages"]
    found = [c for c in everything if (c["name"], c["version"]) in used and c["source"]]
    return sorted(found, key=lambda c: (c["name"], c["version"]))


def licence_files(crate):
    folder = Path(crate["manifest_path"]).parent
    files = sorted(
        file
        for file in folder.rglob("*")
        if LICENCE_FILE.match(file.name)
        and file.suffix != ".rs"
        and "tests" not in file.relative_to(folder).parts
        and file.is_file()
    )
    if " AND " not in crate["license"]:
        for choice in "MIT", "APACHE":
            if any(choice in file.name.upper() for file in files):
                return [f for f in files if choice in f.name.upper() or not CHOICES.search(f.name)]
    return files


def read(file):
    lines = file.read_text(encoding="utf-8").replace("\f", "").splitlines()
    return "\n".join(line.rstrip() for line in lines).strip("\n")


def wrap(text):
    return textwrap.fill(text, 90, break_long_words=False, break_on_hyphens=False)


# Each text once, with everything it's for.
texts = {}


def add(name, text):
    names = texts.setdefault(" ".join(text.split()), (text, []))[1]
    if name not in names:
        names.append(name)


mit = read(ROOT / "LICENSE").split("\n\n", 2)[2]  # without our own copyright line
for name, file in FONTS.items():
    add(name, read(ROOT / file))
add("Rust's standard library", f"The MIT licence\n\nCopyright (c) The Rust Project contributors\n\n{mit}")

used = crates()
mpl = next(read(file) for c in used if c["name"] == "nucleo-matcher" for file in licence_files(c))
for crate in used:
    name = f"{crate['name']} {crate['version']}"
    files = licence_files(crate)
    for file in files:
        add(name, read(file))
    if not files:
        line = next((line for names, line in NO_FILE.items() if re.fullmatch(names, crate["name"])), None)
        if line and "MIT" in crate["license"]:
            add(name, f"The MIT licence\n\n{line}\n\n{mit}")
        elif line and crate["license"] == "MPL-2.0":
            add(name, f"{line}\n\n{mpl}")
        else:
            sys.exit(f"{name} ({crate['license']}) has no licence file: see NO_FILE in {__file__}")

credits = re.search(r"^## Credits\n+(.+?)\n+## ", (ROOT / "README.md").read_text(encoding="utf-8"), re.M | re.S)[1]
credits = re.sub(r"\[([^]]+)\]\((http[^)]+)\)", r"\1 (\2)", credits)
credits = re.sub(r"\[([^]]+)\]\([^)]+\)", r"\1", credits)  # a file of ours: its text is below

parts = [
    "The work of others in termamp",
    wrap(
        "termamp is under the MIT licence: see LICENSE. It's made with the work of many other "
        "people. Here is whose, and under which licences."
    ),
    "\n".join(wrap(line) for line in credits.splitlines()),
    wrap(
        f"The rest is the licences of the fonts, of Rust and of the {len(used)} crates (Rust's "
        "packages) in termamp's programs. Not every program has all of them. The source code "
        "of each crate is at https://crates.io, under its name and version."
    ),
]
for text, names in texts.values():
    # A name and its version stay on one line: the space between them is a hard one here.
    heading = wrap(", ".join(name.replace(" ", "\xa0") for name in names)).replace("\xa0", " ")
    parts.append(f"{'=' * 90}\n{heading}\n{'=' * 90}")
    parts.append(text)
made = ROOT / "THIRD-PARTY-LICENSES.txt"
made.write_bytes(("\n\n".join(parts) + "\n").encode())
print(f"{made.name}: {len(used)} crates, {len(texts)} texts, {made.stat().st_size // 1000} KB")
