# UAD Access for REAPER

A REAPER extension that gives screen reader users access to Universal Audio's complex UADx and UAD Native plug-ins (VST3): the ones whose interface is a web page screen readers can't use, and whose structure (effect slots, swappable models, hidden controls) a plain parameter list doesn't convey. It speaks through [OSARA](https://osara.reaperaccessibility.com/).

## Supported plug-ins

Supported now:

- **Paradise Guitar Studio** and **Paradise Guitar Studio 2**: the whole chain as a tree in signal order, effect slots, amp and cab choice, presets with UA's preset search, and the tuner. Its 24 automation slots can be assigned too, so any of the 544 controls Paradise hides from REAPER (every amp and pedal knob) can be automated in REAPER.
- **Electra 88 Vintage Keys**: piano, three pedal slots, preamp, amp model and studio effects rack as a tree, with presets. Most of these controls (pedal choice, amp model, the studio rack's switches and EQ, the piano settings) aren't exposed to REAPER at all.
- **Waterfall B3 Organ**: drawbar registrations read and typed in one go ("Upper, 8 8, 8 0 0 0, 0 0 0"), and the organ's setup that REAPER can't reach: keyboard split, transpose, MIDI channels, preamp tone, rotary microphones, tuning and noises.
- **Minimoog**: the front panel grouped as on the instrument, including the 14 controls REAPER can't reach, among them OSC Mod, oscillator 3 keyboard control, the modulation sources, the feedback input and velocity.
- **Topline Vocal Suite**: the vocal chain as modules in processing order, each with its on/off switch, style or type, and controls. From REAPER, 8 of its 11 modules can't be switched on or off and no style or type can be chosen. Its custom scale is editable too (each note allowed, removed or ignored).
- **Ravel Grand Piano**: the piano's settings REAPER can't reach (11 of its 15 controls): dynamics, polyphony, pedal, noises, reverb and tuning.
- **Opal Morphing Synth**: 453 of its 534 controls are hidden from REAPER. Its modulation matrix (16 slots, each read in one line: "Mod 3, LFO 1 to FILTER1 CUTOFF, 25.0") and its two multi-segment envelopes (in a grid editor with templates and copy), plus the whole panel grouped as on the instrument.
- **Anthem Synth**: its 16-step sequencer (89 separate parameters in REAPER) in a step grid editor: steps as rows, On, Note, Octave, Gate and Velocity as columns, Space to switch a step, interval names for notes, copy and paste of steps; plus the whole panel.
- **PolyMAX Synth**: the panel grouped as on the instrument, including the 25 controls REAPER can't reach, among them the arpeggiator, the modulation sources and the effect types.
- **Topline Vocal Tune**: an accessible custom-scale editor (allowed and ignored notes, toggled one by one or typed as note names), plus the MIDI settings and Live or Mixing mode that REAPER can't reach.

The goal is to add other complex UA plug-ins, one at a time, each with an interface shaped like the plug-in.

Simpler UA plug-ins (compressors, EQs, preamps, single amps) aren't planned: REAPER's and OSARA's own parameter access already covers them well.

On a track with several supported plug-ins, the actions show a menu to choose one, as OSARA's FX parameters command does.

**Status: alpha (0.0.4-alpha).** It works for its developer; expect rough edges and changes. Bug reports are welcome in the Issues.

**This is an independent project. It is not affiliated with, endorsed by or supported by Universal Audio.** Universal Audio, UAD and the plug-in names used here are trademarks of their owners.

UAD Access relies on how UA's plug-ins work inside (the local control server their own interface uses), which UA doesn't document or support for other software. Any update to UA's plug-ins may break it, without warning.

A note to Universal Audio: if you consider this an unauthorized use of your plug-ins, please be my guest and make it unnecessary: make your plug-in interfaces accessible to screen readers. I built this in a few hours with AI assistance. A well-funded company can do it too.

The user guide is online at <https://ragb.github.io/uad-access-reaper/>. Its source is [docs/en/readme.md](docs/en/readme.md); CI publishes it as HTML on every push to `main`, and the installer's last page offers to open it. The installer doesn't include a copy, as with OSARA.

## How it works

UA's current plug-ins, Paradise included, draw their interface as a web page (WebView2) that has no accessibility information. Each plug-in instance also runs a small local control server inside REAPER. Its own page uses this server to read and change every control. The server speaks a simple text protocol over WebSocket, and UAD Access uses the same protocol:

- It connects only to 127.0.0.1, inside the REAPER process.
- It finds each instance's port among REAPER's listening ports, and asks it which plug-in it is.
- It matches the port to the FX in REAPER by plug-in id. When there are several copies of one plug-in, it compares parameter values.
- It reads names, values with units and choices, and sets values through the server. It reads every change back.

The findings behind this design are in the project history (Phase 0 captures). The `tools/` folder has the probes used:

- `uia_dump.py` dumps the UI Automation and MSAA trees.
- `ws_probe.py` talks to the control server. It refuses set commands unless you pass `--allow-set`.
- `list_params.lua` lists REAPER's host parameters.

## Building

You need Rust (stable, MSVC toolchain) on Windows. For the installer you also need NSIS. To preview the user guide as HTML, as CI publishes it, run `py -m pip install -r tools/requirements.txt` once, then `py tools\build_guide.py guide.html`.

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
- `src/dialog.rs` is the controls window, with the Presets, choice picker and Automation slots windows.
- `src/profile.rs` defines each supported plug-in's tree, chain summary and special controls (slots, registrations, custom scale, automation slots).
- `src/session.rs` runs the requests to the plug-in on a worker thread and reads every change back.
- `src/catalog.rs` reads UA's descriptions of effects, amps and cabs from the plug-in's page code, for the choice picker.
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
