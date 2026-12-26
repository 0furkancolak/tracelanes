#!/usr/bin/env python3
"""Writes THIRD_PARTY_LICENSES.txt. Needs Python 3.11 and `cargo install cargo-about --locked --features cli`.

cargo-about finds the licence of every crate. It leaves a template in place of the copyright
holders when a crate has no licence file, and it skips notices of code that a crate copied from
elsewhere. This script fills both in, and stops when something is still missing.
"""

import json
import re
import subprocess
import tomllib
from fnmatch import fnmatch
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LIST = ROOT / "THIRD_PARTY_LICENSES.txt"
TARGETS = ["aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc"]
RULE = "=" * 80 + "\n"
TEMPLATE_LINE = re.compile(r"^.*<(?:copyright holders?|owner)>.*$", re.MULTILINE)
CRATE_LINE = re.compile(r"^  (\S+ \d\S*)$", re.MULTILINE)
# Notices of copied code. A crate may have them next to its own licence or deeper inside.
COPIED_CODE_NOTICES = ["NOTICE*", "LICENSE-THIRD-PARTY*", "LICENSE-UNICODE*", "third_party/fiat/LICENSE"]


def run(*command):
    return subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True).stdout


def shipped_crates():
    """Returns "name version" of every crate that is a part of the program on either system."""
    crates = set()
    for target in TARGETS:
        tree = run("cargo", "tree", "--locked", "-e", "normal", "--all-features", "--target", target,
                   "--prefix", "none", "--format", "{p}")
        crates |= {re.sub(r"^(\S+) v(\S+).*$", r"\1 \2", line) for line in tree.splitlines() if line}
    return crates


def package_folders():
    metadata = json.loads(run("cargo", "metadata", "--locked", "--all-features", "--format-version", "1"))
    own = set(metadata["workspace_members"])
    return {f"{package['name']} {package['version']}": Path(package["manifest_path"]).parent
            for package in metadata["packages"] if package["id"] not in own}


def notice_for(crate, holders):
    for holder in holders:
        if any(fnmatch(crate, pattern) for pattern in holder["crates"]):
            return holder["notice"]
    raise SystemExit(f"{crate} has no licence file: add its copyright holder to packaging/licenses.toml")


def name_holders(section, holders):
    """Splits a section with a template text into one section for each copyright holder."""
    if not TEMPLATE_LINE.search(section):
        return [section]
    head, text = section.split("\n\n", 1)
    title = head.split("\n", 1)[0]
    crates_by_notice = {}
    for crate in CRATE_LINE.findall(head):
        crates_by_notice.setdefault(notice_for(crate, holders), []).append(crate)
    return [f"{title}\nUsed by:\n" + "".join(f"  {crate}\n" for crate in crates) + "\n"
            + TEMPLATE_LINE.sub(lambda _: notice, text)
            for notice, crates in crates_by_notice.items()]


def copied_code(folders):
    crates_by_text = {}
    for crate, folder in sorted(folders.items()):
        for pattern in COPIED_CODE_NOTICES:
            for file in sorted(folder.rglob(pattern)):
                crates_by_text.setdefault(file.read_text(), set()).add(crate)
    return ["Notice of code copied into other software\nUsed by:\n"
            + "".join(f"  {crate}\n" for crate in sorted(crates)) + f"\n{text.strip()}\n\n"
            for text, crates in crates_by_text.items()]


def extra_section(extra, folders):
    parts = [extra["title"] + "\n", extra.get("text", "")]
    for name in extra.get("files", []):
        crate, _, path = name.partition(":")
        file = folders[crate] / path if path else ROOT / name
        parts.append(file.read_text().strip() + "\n")
    return "\n".join(part for part in parts if part) + "\n"


def main():
    config = tomllib.loads((ROOT / "packaging/licenses.toml").read_text())
    shipped = shipped_crates()
    folders = {crate: folder for crate, folder in package_folders().items() if crate in shipped}
    listing = run("cargo", "about", "generate", "--locked", "--all-features",
                  "-c", "packaging/about.toml", "packaging/about.hbs")
    intro, *sections = listing.split(RULE)
    sections = [part for section in sections for part in name_holders(section, config.get("holder", []))]
    sections += copied_code(folders)
    sections += [extra_section(extra, folders) for extra in config.get("extra", [])]
    text = intro + "".join(RULE + section for section in sections)

    missing = sorted(set(folders) - set(CRATE_LINE.findall(text)))
    if missing:
        raise SystemExit(f"crates without a licence in the list: {', '.join(missing)}")
    if TEMPLATE_LINE.search(text):
        raise SystemExit("the list still has a template in place of a copyright holder")
    LIST.write_text("\n".join(line.rstrip() for line in text.splitlines()) + "\n")
    print(f"{LIST.name}: {len(folders)} crates")


if __name__ == "__main__":
    main()
