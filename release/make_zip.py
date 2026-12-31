"""Packs dist/MDKEnhanced.exe for players: dist/MDKEnhanced-<version>.zip, with README, licence and notices.

    python release/make_zip.py        (after build.sh)
No game files. Stops if the program has this computer's user name or paths in it.
"""
import json, os, re, subprocess, sys, zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
os.chdir(ROOT)
version = re.search(r'^version = "(.+)"', open("Cargo.toml").read(), re.M).group(1)
if not os.path.getsize("work/crt-shaders.pak"):
    sys.exit("no CRT filters in work/crt-shaders.pak")
exe = open("dist/MDKEnhanced.exe", "rb").read()
dll = open("target/i686-pc-windows-msvc/release/mdken.dll", "rb").read()
if dll not in exe:
    sys.exit("the program does not hold the DLL as built: run build.sh")
for word in ("\\users\\", "/users/", "\\" + os.path.basename(os.path.expanduser("~")).lower() + "\\", os.path.basename(ROOT)):
    if any(word.encode(c) in exe.lower() for c in ("ascii", "utf-16le")):
        sys.exit("the program has %r in it" % word)


def crates():
    """The libraries compiled in (not those that only run during the build)."""
    meta = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--locked"], encoding="utf-8"))
    by_name = {(p["name"], p["version"]): p for p in meta["packages"]}
    used = set()
    for crate, target in (("mdken", "i686"), ("MDKEnhanced", "x86_64")):
        out = subprocess.check_output(["cargo", "tree", "--locked", "-p", crate, "--target", target + "-pc-windows-msvc", "-e", "normal,no-proc-macro",
                                       "--prefix", "none", "-f", "{p}"], encoding="utf-8")
        used |= {(l.split()[0], l.split()[1][1:]) for l in out.splitlines() if l.strip()}
    return [by_name[k] for k in sorted(used) if by_name[k]["source"]]


notice = """MDK Enhanced %s

This program is free software: you can redistribute it and/or modify it under the terms of the GNU
General Public License version 3 (LICENSE.txt). It comes with no warranty. Its source is at
https://github.com/framerateuk/mdk-enhanced

It contains no part of the original game: MDK is (c) 1997 Shiny Entertainment; you need your
own copy of the game, from GOG (https://www.gog.com/en/game/mdk). This project is not affiliated with or endorsed by its rights holders.
The program's icon is new artwork, not taken from the game.

The menu comes from ScreamerRally-Recomp by Rick-Barber
(https://github.com/Rick-Barber/ScreamerRally-Recomp), GNU General Public License v3.0.

The CRT filters are a port of ShaderGlass (https://github.com/mausimus/ShaderGlass), Copyright (C) 2021-2025
mausimus (mausimus.net), GNU General Public License v3.0. The program holds the RetroArch slang shaders and
presets of the crt category (https://github.com/libretro/slang-shaders, by the libretro community and the many
shader authors credited in each shader's source) as ShaderGlass compiles them, with their lookup textures.
Each shader keeps the licence its authors gave it (most GPL, some MIT, public domain or other free licences):
see its source in the slang-shaders repository for its authors and terms.

It also has the Rust standard library (MIT or Apache-2.0, https://www.rust-lang.org) and the
libraries below compiled in, with their licences after the list.

""" % version
texts = {}
for p in crates():
    notice += "- %s %s (%s)  %s\n" % (p["name"], p["version"], p["license"], p["repository"] or "")
    folder = os.path.dirname(p["manifest_path"])
    found = [f for f in sorted(os.listdir(folder)) if re.match(r"(?i)(licen[sc]e|copying|notice|unlicense)", f) and os.path.isfile(os.path.join(folder, f))]
    if not found:
        print("no licence file in", p["name"], p["version"], p["license"])
    for f in found:
        texts.setdefault(open(os.path.join(folder, f), encoding="utf-8").read().replace("\r\n", "\n").strip(), []).append(p["name"])
for text, names in texts.items():
    notice += "\n\n%s\n%s\n%s\n\n%s\n" % ("=" * 100, ", ".join(dict.fromkeys(names)), "=" * 100, text)

out = "dist/MDKEnhanced-%s.zip" % version
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    z.writestr(zipfile.ZipInfo.from_file("dist/MDKEnhanced.exe", "MDKEnhanced.exe"), exe, zipfile.ZIP_DEFLATED, 9)
    for name, text in (("README.txt", open("release/README.txt", encoding="utf-8").read()), ("LICENSE.txt", open("LICENSE", encoding="utf-8").read()), ("NOTICE.txt", notice)):
        z.writestr(name, text.replace("\r\n", "\n").replace("\n", "\r\n"))
for i in zipfile.ZipFile(out).infolist():
    print("%9d  %s" % (i.file_size, i.filename))
print(out, os.path.getsize(out))
