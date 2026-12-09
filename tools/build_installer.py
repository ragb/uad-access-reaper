"""Build the release DLL and the Windows installer (NSIS).

    py tools\\build_installer.py [--build-id ID]

--build-id marks a test build: the installer's version becomes <version>+<ID> (CI passes
the run number and commit, e.g. 0.0.1-alpha+12.abc1234). Release builds leave it out.

Needs NSIS (makensis.exe) on PATH or in its default folder, and the "markdown" package
(tools\\requirements.txt) for the user guide. Writes dist\\uad_access_<version>.exe.
"""
import argparse, json, os, shutil, subprocess, sys

ap = argparse.ArgumentParser()
ap.add_argument("--build-id", help="mark a test build, e.g. 12.abc1234")
args = ap.parse_args()

root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
subprocess.run(["cargo", "build", "--release", "--locked"], cwd=root, check=True)
meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--no-deps"],
                                 cwd=root, check=True, capture_output=True, text=True).stdout)
version = meta["packages"][0]["version"]
if args.build_id:
    version += "+" + args.build_id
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
# The user guide as HTML, for the installer to ship.
guide = os.path.join(dist, "readme.html")
subprocess.run([sys.executable, os.path.join(root, "tools", "build_guide.py"), guide], check=True)
subprocess.run([
    makensis, "/V2",
    "/DVERSION=" + version,
    # Windows' file version takes numbers only: 0.0.1-alpha+12.abc -> 0.0.1
    "/DVERSION_NUMBER=" + version.split("-")[0].split("+")[0],
    "/DOUTFILE=" + out,
    "/DDLL=" + dll,
    "/DGUIDE=" + guide,
    "/DCOPYRIGHT=Copyright (C) 2026 Rui Batista",
    "/DPUBLISHER=Rui Batista",
    os.path.join(root, "installer", "uad_access.nsi"),
], check=True)
print("Installer:", out)
