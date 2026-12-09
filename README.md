# UAD Access for REAPER

A REAPER extension that gives screen reader users access to Universal Audio's Paradise Guitar Studio (versions 1 and 2; UADx and UAD Native, VST3). It speaks through [OSARA](https://osara.reaperaccessibility.com/). Other UA plug-ins are deliberately not supported: REAPER's and OSARA's own parameter access already covers them.

**Status: alpha (0.0.1-alpha).** It works for its developer; expect rough edges and changes. Bug reports are welcome in the Issues.

**This is an independent project. It is not affiliated with, endorsed by or supported by Universal Audio.** Universal Audio, UAD and Paradise Guitar Studio are trademarks of their owners.

The user guide is in [docs/en/readme.md](docs/en/readme.md).

## How it works

Paradise draws its interface as a web page (WebView2) that has no accessibility information. Each plug-in instance also runs a small local control server inside REAPER. Its own page uses this server to read and change every control. The server speaks a simple text protocol over WebSocket, and UAD Access uses the same protocol:

- It connects only to 127.0.0.1, inside the REAPER process.
- It finds each instance's port among REAPER's listening ports, and asks it which plug-in it is.
- It matches the port to the FX in REAPER by plug-in id. When there are several copies of one plug-in, it compares parameter values.
- It reads names, values with units and choices, and sets values through the server. It reads every change back.

The findings behind this design are in the project history (Phase 0 captures). The `tools/` folder has the probes used:

- `uia_dump.py` dumps the UI Automation and MSAA trees.
- `ws_probe.py` talks to the control server. It refuses set commands unless you pass `--allow-set`.
- `list_params.lua` lists REAPER's host parameters.

## Building

You need Rust (stable, MSVC toolchain) on Windows.

    cargo build --release
    py tools\install.py            (builds, then copies the DLL into REAPER's UserPlugins; quit REAPER first)
    py tools\build_installer.py    (builds, then makes dist\uad_access_<version>.exe; needs NSIS)

The installer script, `installer/uad_access.nsi`, follows OSARA's: licence, standard or portable REAPER, the DLL into UserPlugins, and an uninstaller for standard installations. It runs without administrator rights and refuses to run while REAPER is open.

Continuous integration (`.github/workflows/build.yml`, modelled on OSARA's) runs the tests and builds the installer for every push to `main` and every pull request; the installer is downloadable from the run's artifacts. Tests that need Paradise installed skip themselves on GitHub's machines.

Releasing: set the version in `Cargo.toml` (for example `0.0.2-alpha`), commit, then push a matching tag (`git tag v0.0.2-alpha` and `git push origin v0.0.2-alpha`). CI checks that the tag matches, builds the installer and publishes a GitHub release with it; a version with a suffix such as `-alpha` becomes a pre-release.

Source layout:

- `src/lib.rs` is the entry point and registers the actions, the keyboard hook and the timer.
- `src/host.rs` handles REAPER access, OSARA speech and finding the target FX.
- `src/uapw.rs` is the UA control-server client.
- `src/discovery.rs` finds which port belongs to which FX.
- `src/dialog.rs` is the controls window.
- `src/slider_a11y.rs` makes a slider expose a text value, the same technique as OSARA's.
- `src/capture.rs` writes the diagnostic capture.
- `src/search.rs` is the preset search, over the index files the plug-in ships.
- `src/embed.rs` runs the plug-in's own embedding model (its `embedding_model.gguf`) for that search, so nothing is downloaded.

## Licence

GNU General Public License version 2; see `COPYING.txt`. Copyright (C) 2026 Rui Batista.

Dependencies:

- reaper-rs (MIT).
- tungstenite, serde_json and windows-rs (MIT or Apache-2.0, used under MIT).

The keyboard handling and the text slider follow OSARA's design (GPL v2).
