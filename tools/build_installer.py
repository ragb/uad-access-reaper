"""Build the release DLL and the Windows installer (NSIS).

    py tools\\build_installer.py

Needs NSIS (makensis.exe) on PATH or in its default folder. Writes
dist\\uad_access_<version>.exe.
"""
import json, os, shutil, subprocess, sys

root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
subprocess.run(["cargo", "build", "--release"], cwd=root, check=True)
meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--no-deps"],
                                 cwd=root, check=True, capture_output=True, text=True).stdout)
version = meta["packages"][0]["version"]
dll = os.path.join(meta["target_directory"], "release", "reaper_uad_access.dll")

makensis = shutil.which("makensis")
if not makensis:
    for base in (os.environ.get("ProgramFiles(x86)"), os.environ.get("ProgramFiles")):
        if base and os.path.exists(os.path.join(base, "NSIS", "makensis.exe")):
            makensis = os.path.join(base, "NSIS", "makensis.exe")
            break
if not makensis:
    sys.exit("makensis.exe not found: install NSIS (https://nsis.sourceforge.io).")

dist = os.path.join(root, "dist")
os.makedirs(dist, exist_ok=True)
out = os.path.join(dist, "uad_access_%s.exe" % version)
subprocess.run([
    makensis, "/V2",
    "/DVERSION=" + version,
    "/DVERSION_NUMBER=" + version.split("-")[0],
    "/DOUTFILE=" + out,
    "/DDLL=" + dll,
    "/DCOPYRIGHT=Copyright (C) 2026 Rui Batista",
    "/DPUBLISHER=Rui Batista",
    os.path.join(root, "installer", "uad_access.nsi"),
], check=True)
print("Installer:", out)
