#!/usr/bin/env python3
"""Package a verified WordCraft executable as a local macOS app."""

import argparse
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import tempfile


CHANNELS = {
    "patched": ("WordCraft Patched", "local.wordcraft.patched"),
    "local": ("WordCraft-local", "local.wordcraft.local"),
    "test": ("WordCraft-test", "local.wordcraft.test"),
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--channel", choices=CHANNELS, default="patched")
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    app_name, bundle_id = CHANNELS[args.channel]
    profile = Path.home() / "Library" / "Application Support" / app_name
    if not re.fullmatch(r"v\d+\.\d+\.\d+", args.tag):
        parser.error("expected a stable release tag, such as v0.20.0")
    if not re.fullmatch(r"[0-9a-f]{40}", args.revision):
        parser.error("expected a full source commit hash")
    if args.output.name != f"{app_name}.app":
        parser.error(f"output must be named {app_name}.app")
    if args.output.exists() or args.output.is_symlink():
        parser.error(f"bundle already exists at {args.output}")

    packaging = args.source / "packaging" / "macos"
    version = args.tag[1:]
    template = (packaging / "Info.plist.in").read_text()
    plist = plistlib.loads(template.replace("@VERSION@", version)
                           .replace("@SHORT_VERSION@", version)
                           .replace("@BUILD_SHA@", args.revision).encode())
    plist["CFBundleName"] = app_name
    plist["CFBundleDisplayName"] = app_name
    plist["CFBundleIdentifier"] = bundle_id
    plist["LSEnvironment"] = {"WORDCRAFT_PROFILE_DIR": str(profile)}
    if args.channel != "local":
        for key in ("CFBundleDocumentTypes", "CFBundleURLTypes", "UTExportedTypeDeclarations", "UTImportedTypeDeclarations"):
            plist.pop(key, None)
    if args.channel != "test":
        plist["WordCraftPatchBaseRelease"] = args.tag

    args.output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".package-", dir=args.output.parent) as scratch:
        bundle = Path(scratch) / args.output.name
        contents = bundle / "Contents"
        executable = contents / "MacOS" / plist["CFBundleExecutable"]
        executable.parent.mkdir(parents=True)
        shutil.copyfile(args.binary, executable)
        executable.chmod(0o755)

        resources = contents / "Resources"
        resources.mkdir()
        shutil.copyfile(args.source / "assets" / "app-icon" / "wordcraft.icns", resources / "WordCraft.icns")
        for name in ("LICENSE-MIT", "LICENSE-APACHE", "NOTICE", "ATTRIBUTION.md"):
            shutil.copyfile(args.source / name, resources / name)
        (contents / "PkgInfo").write_bytes(b"APPL????")
        (contents / "Info.plist").write_bytes(plistlib.dumps(plist, sort_keys=False))

        subprocess.run(["/usr/bin/plutil", "-lint", contents / "Info.plist"], check=True)
        subprocess.run([
            "/usr/bin/codesign", "--force", "--sign", "-", "--timestamp=none", "--options", "runtime",
            "--entitlements", packaging / "entitlements.plist", bundle,
        ], check=True)
        subprocess.run(["/usr/bin/codesign", "--verify", "--strict", "--deep", bundle], check=True)
        bundle.rename(args.output)
    print(args.output.resolve())


if __name__ == "__main__":
    main()
