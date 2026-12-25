#!/usr/bin/env python3
"""Recover the 0.22.0 Apple silicon build from the two WordCraft-local forks."""

import argparse
import os
from pathlib import Path
import platform
import plistlib
import shutil
import subprocess as sp
import sys
import tempfile

HERE = Path(__file__).resolve().parent
APP = "7988363a052201c406f801dffae0a45eb50c49fe"
LIB = "8173df5134a9706c48148be52b90af118d234233"
FONTS = "b076417b5880bd4154bd22f00695b1d28c6bea83"
I18N = "02f5956811881daad9ea25c87501671b1e140a97"
SOURCES = [
    ("app", "peterstev/wordcraft", APP, 12),
    ("craft-libs", "peterstev/craft-libs", LIB, 6),
    ("craft-fonts", "storytold/craft-fonts", FONTS, 1),
    ("craft-i18n", "storytold/craft-i18n", I18N, 1),
]
NAME = "WordCraft-local.app"
VERSION = "0.22.0"


def run(*args, **options):
    sp.run(list(map(str, args)), check=True, **options)


def read(*args, **options):
    return sp.check_output(list(map(str, args)), text=True, **options).strip()


def require(value, message):
    if not value:
        raise SystemExit(message)


def verify_sources(root):
    for directory, repo, sha, _ in SOURCES:
        path = root / directory
        require(read("git", "-C", path, "rev-parse", "HEAD") == sha, "Wrong revision for " + repo)
        require(not read("git", "-C", path, "status", "--porcelain"), "Unexpected edits in " + repo)
        print(repo, sha, flush=True)
    src = root / "app"
    require((src / "craft-i18n.rev").read_text().strip() == I18N, "Language revision mismatch")
    require("craft-fonts-ref: " + FONTS in (src / ".github/workflows/release.yml").read_text(), "Font revision mismatch")
    urls = [line for line in (src / "Cargo.lock").read_text().splitlines() if line.startswith('source = "git+https://github.com/storytold/craft-libs?')]
    require(len(urls) == 113 and all(line.endswith("rev=" + LIB + "#" + LIB + '"') for line in urls), "Shared dependency mismatch")


def fetch(root, env):
    for directory, repo, sha, depth in SOURCES:
        path = root / directory
        run("git", "init", "-q", path)
        run("git", "-C", path, "remote", "add", "origin", "https://github.com/" + repo + ".git")
        run("git", "-C", path, "fetch", "--no-tags", "--depth", depth, "origin", sha)
        run("git", "-C", path, "checkout", "--detach", sha)
    verify_sources(root)
    # Keep the identity in Cargo.lock. Only the transport used by this fetch changes.
    network = dict(env, CARGO_NET_GIT_FETCH_WITH_CLI="true", CARGO_NET_OFFLINE="false",
                   GIT_CONFIG_COUNT="1", GIT_CONFIG_KEY_0="url.https://github.com/peterstev/craft-libs.insteadOf",
                   GIT_CONFIG_VALUE_0="https://github.com/storytold/craft-libs")
    run("cargo", "fetch", "--locked", "--target", "aarch64-apple-darwin", cwd=root / "app", env=network)


def verify_cache(root):
    libs = list((root / "cargo/git/checkouts").glob("craft-libs-*/*/.git"))
    require(len(libs) == 1, "Expected one shared Git checkout")
    cached = libs[0].parent
    require(read("git", "-C", cached, "rev-parse", "HEAD") == LIB, "Cached shared revision mismatch")
    run("git", "-C", cached, "diff", "--exit-code", "HEAD", "--quiet")


def package(root):
    src = root / "app"
    engine = root / "target/release/wordcraft"
    expected = f"wordcraft {VERSION} ({APP[:8]})"
    require(read(engine, "--version") == expected, "Executable revision mismatch")
    require(read("/usr/bin/lipo", "-archs", engine) == "arm64", "Expected an arm64 build")
    dest = root / "packages"
    dest.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root) as scratch:
        app = Path(scratch) / NAME
        run(sys.executable, HERE / "package-app.py", "--channel", "local", "--source", src,
            "--binary", engine, "--tag", "v" + VERSION, "--revision", APP, "--output", app)
        licences = sorted((root / "craft-fonts/fonts").glob("*/OFL.txt"))
        require(len(licences) == 13, "Missing font notices")
        for notice in licences:
            shutil.copyfile(notice, app / "Contents/Resources" / ("OFL-" + notice.parent.name + ".txt"))
        info = app / "Contents/Info.plist"
        data = plistlib.loads(info.read_bytes())
        data.update(WordCraftSharedBuildCommit=LIB, WordCraftFontsBuildCommit=FONTS, WordCraftI18nBuildCommit=I18N)
        info.write_bytes(plistlib.dumps(data, sort_keys=False))
        run("/usr/bin/codesign", "--force", "--sign", "-", "--timestamp=none", "--options", "runtime",
            "--entitlements", src / "packaging/macos/entitlements.plist", app)
        run(sys.executable, HERE / "package-local-installer.py", app, dest)
        package_path = dest / f"WordCraft-local {VERSION} ({APP[:8]}, Apple silicon).pkg"
        expanded = Path(scratch) / "expanded"
        run("/usr/sbin/pkgutil", "--expand-full", package_path, expanded)
        payload = expanded / "WordCraftLocal.pkg/Payload" / NAME
        run("/usr/bin/codesign", "--verify", "--strict", "--deep", payload)
        result = plistlib.loads((payload / "Contents/Info.plist").read_bytes())
        for key in ("WordCraftBuildCommit", "WordCraftSharedBuildCommit", "WordCraftFontsBuildCommit", "WordCraftI18nBuildCommit"):
            require(result[key] == data[key], "Packaged revision mismatch for " + key)
        require(result["CFBundleExecutable"] == "WordCraftLocalLauncher", "Launcher missing")
        require(result["CFBundleShortVersionString"] == VERSION, "Incorrect version")
        for executable in ("WordCraft", "WordCraftLocalLauncher"):
            require(read(payload / "Contents/MacOS" / executable, "--version") == expected, "Incorrect packaged version")
        for notice in licences:
            saved = payload / "Contents/Resources" / ("OFL-" + notice.parent.name + ".txt")
            require(saved.read_bytes() == notice.read_bytes(), "Incorrect font notice")
        print("Verified", expected, "with launcher, signature and all 13 font notices")
        print(package_path)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("directory", type=Path, help="new directory for fresh sources, cache, compiler output and installer")
    cli.add_argument("--jobs", type=int, default=6)
    cli.add_argument("--step", choices=("all", "fetch", "build", "package", "verify"), default="all")
    args = cli.parse_args()
    require(platform.system() == "Darwin" and platform.machine() == "arm64", "Run on Apple silicon macOS")
    require(__debug__, "Run Python without -O so that all checks are active")
    require(read("rustc", "--version").startswith("rustc 1.95.0 "), "Select Rust 1.95.0 first")
    require(read("cargo", "--version").startswith("cargo 1.95.0 "), "Select Cargo 1.95.0 first")
    require(args.jobs > 0, "Choose a positive job count")
    root = args.directory.resolve()
    env = dict(os.environ, CARGO_HOME=str(root / "cargo"), CARGO_TARGET_DIR=str(root / "target"),
               CARGO_NET_OFFLINE="true", CARGO_INCREMENTAL="0", CARGO_PROFILE_RELEASE_LTO="false",
               CARGO_PROFILE_RELEASE_OPT_LEVEL="2", CARGO_PROFILE_RELEASE_CODEGEN_UNITS="32",
               CARGO_PROFILE_RELEASE_STRIP="symbols", WORDCRAFT_BUILD_SHA=APP,
               CRAFT_FONTS_DIR=str(root / "craft-fonts"), CRAFT_I18N_DIR=str(root / "craft-i18n"))
    if args.step in ("all", "fetch"):
        root.mkdir(parents=True, exist_ok=False)
        fetch(root, env)
    verify_sources(root)
    verify_cache(root)
    if args.step in ("all", "build"):
        run("cargo", "build", "--release", "--frozen", "-p", "wordcraft", "--jobs", args.jobs, cwd=root / "app", env=env)
        verify_sources(root)
    if args.step in ("all", "package"):
        package(root)


if __name__ == "__main__":
    main()
