from hashlib import sha256
from pathlib import Path
import sys

import plistlib
import subprocess
import tempfile
import xml.etree.ElementTree as ET

source = Path(sys.argv[1]).resolve(strict=True)
output_dir = Path(sys.argv[2]).resolve(strict=True)
launcher_source = Path(__file__).resolve().with_name("wordcraft-local-launcher.m")
name = "WordCraft-local"
bundle_name = f"{name}.app"
bundle_id = "local.wordcraft.local"
component_id = f"{bundle_id}.pkg"
source_info = plistlib.loads((source / "Contents/Info.plist").read_bytes())
commit = source_info["WordCraftBuildCommit"]
version = source_info["CFBundleShortVersionString"]
document_types = source_info.get("CFBundleDocumentTypes", [])
assert source.name == bundle_name and source_info["CFBundleIdentifier"] == bundle_id
assert source_info["WordCraftPatchBaseRelease"] == f"v{version}"
if not any(
    "org.openxmlformats.wordprocessingml.document" in entry.get("LSItemContentTypes", [])
    and entry.get("CFBundleTypeRole") == "Editor"
    and entry.get("LSHandlerRank") == "Alternate"
    for entry in document_types
):
    raise ValueError("WordCraft-local must declare DOCX as an alternate editor for Finder Open With")
output = output_dir / f"{name} {version} ({commit[:8]}, Apple silicon).pkg"


def invoke(*args, **kwargs):
    return subprocess.run([str(arg) for arg in args], check=True, **kwargs)


def digest(path):
    checksum = sha256()
    with path.open("rb") as data:
        for block in iter(lambda: data.read(1024 * 1024), b""):
            checksum.update(block)
    return checksum.hexdigest()


def verify_app(app):
    invoke("/usr/bin/codesign", "--verify", "--strict", "--deep", app)
    engine = app / "Contents/MacOS/WordCraft"
    assert subprocess.check_output(["/usr/bin/lipo", "-archs", engine], text=True).strip() == "arm64"
    assert subprocess.check_output([engine, "--version"], text=True).strip() == f"wordcraft {version} ({commit[:8]})"
    return digest(engine)


if output.exists() or output.is_symlink():
    raise FileExistsError(output)
verify_app(source)
with tempfile.TemporaryDirectory(prefix=".wordcraft-local-installer-", dir=output.parent) as temporary:
    work = Path(temporary)
    payload = work / "payload"
    payload.mkdir()
    app = payload / bundle_name
    invoke("/usr/bin/ditto", source, app)

    plist_path = app / "Contents/Info.plist"
    plist = plistlib.loads(plist_path.read_bytes())
    assert plist["WordCraftBuildCommit"] == commit
    for key in ("LSEnvironment", "UTExportedTypeDeclarations", "UTImportedTypeDeclarations"):
        plist.pop(key, None)
    plist.update(CFBundleName=name, CFBundleDisplayName=name, CFBundleIdentifier=bundle_id, CFBundleExecutable="WordCraftLocalLauncher")
    plist_path.write_bytes(plistlib.dumps(plist, sort_keys=False))
    launcher = app / "Contents/MacOS/WordCraftLocalLauncher"
    invoke("/usr/bin/clang", "-arch", "arm64", "-mmacosx-version-min=11.0", "-Wall", "-Wextra", "-Werror",
           "-fobjc-arc", "-fobjc-link-runtime", "-framework", "Foundation", launcher_source, "-o", launcher)
    engine = app / "Contents/MacOS/WordCraft"
    assert digest(engine) == digest(source / "Contents/MacOS/WordCraft")
    invoke("/usr/bin/codesign", "--force", "--sign", "-", "--timestamp=none", "--options", "runtime",
           "--identifier", f"{bundle_id}.engine", engine)
    invoke("/usr/bin/codesign", "--force", "--sign", "-", "--timestamp=none", "--options", "runtime", app)
    engine_hash = verify_app(app)
    assert subprocess.check_output([launcher, "--version"], text=True).strip() == f"wordcraft {version} ({commit[:8]})"

    component = work / "WordCraftLocal.pkg"
    invoke("/usr/bin/pkgbuild", "--root", payload, "--install-location", "/Applications",
           "--ownership", "recommended", "--identifier", component_id, "--version", version, component)

    distribution = work / "Distribution.xml"
    invoke("/usr/bin/productbuild", "--synthesize", "--package", component, distribution)
    xml = ET.parse(distribution)
    installer = xml.getroot()
    title = ET.Element("title")
    title.text = name
    installer.insert(0, title)
    options = installer.find("options")
    if options is None:
        options = ET.SubElement(installer, "options")
    options.set("hostArchitectures", "arm64")
    ET.SubElement(installer, "domains", enable_anywhere="false", enable_currentUserHome="true", enable_localSystem="false")
    close_rule = ET.SubElement(installer, "pkg-ref", id=component_id)
    ET.SubElement(ET.SubElement(close_rule, "must-close"), "app", id=bundle_id)
    xml.write(distribution, encoding="UTF-8", xml_declaration=True)
    staged = work / output.name
    invoke("/usr/bin/productbuild", "--distribution", distribution, "--package-path", work, staged)

    expanded = work / "expanded"
    invoke("/usr/sbin/pkgutil", "--expand-full", staged, expanded)
    installed_distribution = ET.parse(expanded / "Distribution")
    required_to_close = installed_distribution.findall(f"./pkg-ref[@id='{component_id}']/must-close/app")
    assert [app.get("id") for app in required_to_close] == [bundle_id]
    installed = list(expanded.glob(f"*.pkg/Payload/{bundle_name}"))
    assert len(installed) == 1, installed
    assert verify_app(installed[0]) == engine_hash
    installed_plist = plistlib.loads((installed[0] / "Contents/Info.plist").read_bytes())
    assert installed_plist["CFBundleIdentifier"] == bundle_id
    assert installed_plist["WordCraftBuildCommit"] == commit
    assert installed_plist["CFBundleDocumentTypes"] == document_types
    assert "LSEnvironment" not in installed_plist
    package_info = ET.parse(next(expanded.glob("*.pkg/PackageInfo"))).getroot()
    assert package_info.get("install-location") == "/Applications"
    assert package_info.find("scripts") is None
    staged.rename(output)
print(output)
print(f"SHA-256 {digest(output)}")
