"""Build the release DLL and copy it into REAPER's UserPlugins folder.

    py tools\install.py

REAPER loads extensions only at startup: quit REAPER before running this (the copy fails
while REAPER has the DLL loaded), then start REAPER again.
"""
import json, os, shutil, subprocess, sys

root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
subprocess.run(["cargo", "build", "--release"], cwd=root, check=True)
meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--no-deps"],
                                 cwd=root, check=True, capture_output=True, text=True).stdout)
dll = os.path.join(meta["target_directory"], "release", "reaper_uad_access.dll")
dest_dir = os.path.join(os.environ["APPDATA"], "REAPER", "UserPlugins")
dest = os.path.join(dest_dir, "reaper_uad_access.dll")
try:
    shutil.copyfile(dll, dest)
except PermissionError:
    sys.exit("Could not replace %s: REAPER is probably running. Quit REAPER and try again." % dest)
print("Installed", dest)
