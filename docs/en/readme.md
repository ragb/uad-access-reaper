# UAD Access for REAPER: user guide

UAD Access gives screen reader users access to Universal Audio's complex plug-ins (UADx or UAD Native, VST3) inside REAPER. This version supports Paradise Guitar Studio (versions 1 and 2), Electra 88 Vintage Keys, Waterfall B3 Organ, Minimoog, Ravel Grand Piano, PolyMAX Synth, Opal Morphing Synth, Topline Vocal Suite and Topline Vocal Tune; other complex UA plug-ins are planned. It speaks through OSARA, so it works with any screen reader OSARA supports, such as NVDA, JAWS or Narrator.

**This is an alpha version (0.0.5-alpha).** It works, but it has only been tested by its developer, and things may change or break. Back up your projects, and please report problems.

UAD Access is an independent project. It is not affiliated with, endorsed by or supported by Universal Audio. It relies on how UA's plug-ins work inside, which UA doesn't document or support, so any update to UA's plug-ins may break it without warning.

## What it does

These plug-ins draw their interface as a web page that screen readers can't use. Behind that page, each plug-in has its own control channel. UAD Access talks to that channel directly. This means:

- you get every control by its real name, with its value as the plug-in displays it, units included (for example "Output, -8 dB" or "Ratio, 4:1");
- you get the controls REAPER can't automate as well;
- the plug-in window doesn't need to be open;
- after every change, UAD Access reads the value back from the plug-in and tells you the actual result. If nothing changed, it says "No change".

This version gives you a controls window shaped like each supported plug-in:

- **Paradise Guitar Studio:** the signal chain as a tree, where you change, move and switch effects, with presets, preset search and a spoken tuner. See "The Paradise tree".
- **Electra 88 Vintage Keys:** the piano, pedals, preamp, amp and studio rack as a tree, where you change and switch pedals and choose the amp model, with presets. Many of these controls can't be reached from REAPER at all, because Electra doesn't expose them as parameters. See "The Electra 88 tree".
- **Waterfall B3 Organ:** the drawbars as registrations you can read and type in one go, plus the organ's setup that REAPER can't reach (keyboard split, transpose, MIDI channels, preamp tone, rotary microphones, tuning and noises), with presets. See "The Waterfall B3 tree".
- **Minimoog:** the front panel grouped as on the instrument, including the switches REAPER can't reach (oscillator modulation, oscillator 3 keyboard control, modulation sources, the feedback input, velocity and keyboard settings), with presets. See "The Minimoog tree".
- **Topline Vocal Suite:** the whole vocal chain as modules you can switch on and off, with their styles and types, none of which REAPER can reach for most modules, with presets. See "The Topline Vocal Suite tree".
- **Ravel Grand Piano:** the piano's settings, most of which REAPER can't reach (dynamics, polyphony, pedal, noises, reverb, tuning). See "Ravel and PolyMAX".
- **PolyMAX Synth:** the panel grouped as on the instrument, including the arpeggiator, the modulation sources and the effect types, which REAPER can't reach. See "Ravel and PolyMAX".
- **Opal Morphing Synth:** its modulation matrix and two multi-segment envelopes, none of which REAPER can reach, plus the whole panel. See "The Opal tree".
- **Anthem Synth:** its 16-step sequencer in a step grid editor, instead of 89 separate parameters, plus the whole panel with the 14 controls REAPER can't reach. See "The Anthem tree".
- **Topline Vocal Tune:** an accessible editor for its custom scale (which notes are allowed and which are ignored), plus its MIDI settings and Live or Mixing mode, which REAPER can't reach. See "The Topline Vocal Tune tree".

Other Universal Audio plug-ins aren't supported yet, and the actions ignore them. For those, use REAPER's and OSARA's own parameter access. Support for other complex UA plug-ins is planned; simple ones like compressors and EQs are already well covered by REAPER and OSARA.

## Requirements

- REAPER 7 on Windows.
- OSARA, which provides the speech.
- At least one supported plug-in, UADx or UAD Native, in VST3 format: Paradise Guitar Studio, Paradise Guitar Studio 2, Electra 88 Vintage Keys, Waterfall B3 Organ, Minimoog, Ravel Grand Piano, PolyMAX Synth, Opal Morphing Synth, Topline Vocal Suite or Topline Vocal Tune.

## Installing

1. Quit REAPER. The installer won't run while REAPER is open.
2. Run `uad_access_<version>.exe`. It works like OSARA's installer:
    - accept the licence;
    - choose "Standard installation" for a normal REAPER, or "Portable installation" and then the portable REAPER's folder;
    - UAD Access installs into REAPER's UserPlugins folder. It doesn't need administrator rights.
3. Start REAPER.

This guide is online at https://ragb.github.io/uad-access-reaper/, and the installer's last page offers to open it. To update, run the new installer over the old one.

To uninstall a standard installation, use "UAD Access for REAPER" in Windows' Installed apps, with REAPER closed. For a portable installation, delete `reaper_uad_access.dll` from its UserPlugins folder, and the "UAD Access" folder.

## Actions

UAD Access adds five actions to REAPER's Action List. They have no keyboard shortcut by default, so assign your own: in the Actions window, search for "UAD Access", select the action, and choose "Add" under Shortcuts.

- **UAD Access: Open controls of the supported UA plug-in in focus or on the selected track.** Opens the controls window. It acts on the supported plug-in whose FX window has focus. If none has focus, it looks at the first selected track, in its FX and then its input FX. With one supported plug-in there, it opens that one. With several, a menu lists them, as OSARA's FX parameters command does: arrow to the one you want and press Enter, or Escape to cancel. Input FX are marked "(input FX)" in the menu, and the window title says "input FX" when it's on one. The Presets and diagnostic capture actions choose the same way.
- **UAD Access: Presets of the UA plug-in in focus or on the selected track.** Opens the Presets window. This works with any UA plug-in, not only the supported ones. For a supported plug-in, the controls window opens behind it. For any other UA plug-in (a channel strip, a compressor, a guitar amp), only the Presets window opens, and closing it closes everything. You can still change those plug-ins' controls with REAPER and OSARA, as usual.
- **UAD Access: Save a diagnostic capture of the supported UA plug-in in focus or on the selected track.** Writes a text file describing the plug-in and everything UAD Access sees, and tells you where it saved it. Send that file to the developer when something doesn't work.
- **UAD Access: Speak the output meter of the UA plug-in in focus or on the selected track.** Speaks the plug-in's output meter, as OSARA's J key speaks a track's peak. This works with any UA plug-in that has meters, not only the supported ones (see "Meters" below).
- **UAD Access: Speak all meters of the UA plug-in in focus or on the selected track.** Speaks every meter the plug-in has, in order.

## The controls window

The title names the plug-in and its track, for example "Paradise Guitar Studio 2, track 1 guitar - UAD Access". Tab and Shift+Tab move between these parts:

- **Controls:** a tree of the controls, each with its current value, in signal order (see "The Paradise tree", "The Electra 88 tree", "The Waterfall B3 tree", "The Minimoog tree", "The Topline Vocal Suite tree", "The Topline Vocal Tune tree", "Ravel and PolyMAX" and "The Opal tree" below).
    - Up and Down arrows move between items. Right arrow opens a branch, Left arrow closes it or goes to its parent, as in any tree.
    - Ctrl+Right arrow and Ctrl+Left arrow change the selected item's value. Add Shift for a bigger step.
    - The new value is spoken after each change.
- **Value:** a slider for the selected control. Its spoken value is the plug-in's own text.
    - Up or Right arrow: next value, or a small step up.
    - Down or Left arrow: previous value, or a small step down.
    - Page Up and Page Down: a big step up or down.
    - Home: the minimum, or the first choice.
    - End: the maximum, or the last choice.
- **Type a value:** type a number (for example `-6`, or `-6,5` or `-6.5` with decimals), or the name or start of a choice (for example `4:1`), then press Enter. The result is spoken.
- **Filter:** type part of a control's name to shorten the list. The filter always searches every control, including the ones the Paradise view leaves out.
- **Presets...:** opens the Presets window (below). Ctrl+P does the same from anywhere in the controls window.
- **Automation slots...:** Paradise only. Opens the Automation slots window (see "Automation slots (Paradise)"). Ctrl+M does the same.
- **Close:** closes the window. Escape also closes it.

Ctrl+J speaks the plug-in's output meter, and Ctrl+Shift+J speaks all its meters, from anywhere in the controls window (see "Meters" below).

Small steps go to the next value the plug-in actually displays, so you never hear the same value twice. At the end of a range you'll hear "No change" with the value.

If you change a control with the mouse or by automation while the window is open, the tree updates to match. After a preset loads, from this window or anywhere else, UAD Access re-reads every control, because the plug-in doesn't announce those changes itself. A preset loaded from elsewhere is announced as "Preset" and its name.

Undo works exactly as it does with the plug-in's own window: REAPER's undo covers the controls Paradise exposes to REAPER as parameters (the ones you can also automate). Changes to the other controls aren't undoable, in UA's window or here.

## The Presets window

Open it with the Presets button or Ctrl+P in the controls window, or straight from REAPER with the action "UAD Access: Presets of the UA plug-in in focus or on the selected track", which works with any UA plug-in. It works like the plug-in's own preset browser:

- **Search:** type and press Enter.
    - The label reads "Search, describe your tone". Type a description such as "crunchy verby rhythm" or "clean with tape echo". UAD Access says how many presets it found and the first one, and moves you to the list.
    - Paradise Guitar Studio 2: this is the same search as "Describe your tone" in UA's own browser.
    - Paradise Guitar Studio 1: UA's own window has no search, but the plug-in ships a search index, and UAD Access uses it.
    - Either way, UAD Access uses the AI model and the search index that come with the plug-in, so there's nothing extra to download. The first search after REAPER starts takes a moment while the model loads.
    - Electra 88 has no search index, so its label reads "Search by name", and the list shows the presets whose name contains what you typed. The same happens for Paradise if its search index files are missing.
    - Pressing Enter with the field empty shows all presets again.
- **Presets:** all presets, or the search results. Your own are marked "(user)". Moving to a preset loads it after a short pause, so you can arrow through and hear each one. UAD Access then says "Loaded" and the preset's name. Enter loads the selected preset right away.
    - If you've changed the sound since its preset was loaded, UAD Access doesn't throw those changes away: moving to another preset says, for example, "Clean Machine has unsaved changes. Press Enter to load Big Muff anyway, or use Save preset as first." Until you load or save a preset, moving in the list only selects presets; press Enter on one to load it. This counts changes made in UAD Access, and changes the plug-in itself reports as unsaved.
- **Description:** the selected preset's description, as UA wrote it.
- **Save preset as:** saves the current settings as a new user preset. REAPER asks for the name. Where the plug-in can save presets itself (Paradise, PolyMAX), it does; UAD Access then checks the preset list and tells you whether it's there. Most other UA plug-ins, including Electra 88, Waterfall B3, Opal, Anthem, the channel strips and the guitar amps, can't save presets through UAD Access's connection, so UAD Access writes the preset file itself, in the same format and folder as the plug-in's own Save button (Documents, Universal Audio, Presets, Plug-Ins). It holds the same settings as the plug-in's factory presets, not setup such as master tuning or MIDI channels. If a user preset of that name exists, it asks for another name.
- **Close:** returns to the controls window. Escape does the same. For a plug-in without a controls window, it closes the Presets window.

## The Paradise tree

Paradise 2 has 643 controls and Paradise 1 has 499, but most belong to effects and amps that aren't in use. The Controls tree shows only what's in use, in signal order. Both versions work the same way; version 1 just has fewer amps, cabs and effects to choose from.

Each top-level branch speaks its name followed by its current state, which depends on your settings. For example, the Amp branch might read "Amp, Dream '65", and the Gate branch "Gate, Off". The branches, in order:

1. **Input:** Input Trim and Input Mode.
2. **Gate:** says whether the noise gate is on or off. Ctrl+Left and Ctrl+Right turn it on or off. Inside are its knobs and Gate Position.
3. **Pre-FX:** says whether the section is on or off. Ctrl+Left and Ctrl+Right turn the whole section on or off. Inside are Pre-FX Output and the five slots. Each slot says its number, its effect and whether the effect is off, for example "Slot 3, Gold Overdrive, off", or "Slot 2, empty". Inside a slot are that effect's knobs, named without the section prefix, for example "Gold Overdrive Gain, 6.0".
4. **Amp:** says the current amp model. Ctrl+Left and Ctrl+Right change the amp model. Inside are Amp Power, Amp Output and only that amp's knobs.
5. **Cab:** says the current cab and mic. Ctrl+Left and Ctrl+Right change it. Inside are Room and Room Type.
6. **Post-FX:** the same layout as Pre-FX.
7. **Output:** Output, Limiter and Power.
8. **Tempo:** says where the tempo for delays and modulation comes from, DAW or Manual. Ctrl+Left and Ctrl+Right switch between them. Tempo Manual appears inside only when it's set to Manual.
9. **Tuner:** says whether the tuner is on or off. Ctrl+Left and Ctrl+Right turn it on or off. Inside are Tuner Mode, Tuner Reference A and Tuner Mute Output.

When you change a slot's effect or the amp, the tree updates to show the new knobs. Branches you opened stay open.

Keys on a slot in the Controls tree. Enter only works on the slot item itself; the other keys also work on any of the slot effect's knobs, and after Delete or a move the selection goes to the slot:

- Ctrl+Left and Ctrl+Right arrows: the previous or next effect for this slot. Each section can hold each effect only once. If you choose an effect that's already in another slot of the section, the plug-in swaps the two slots.
- Enter: opens the effect picker (see below).
- Space: turns the slot's effect on or off. In the plug-in's window, this is Shift-click.
- Delete: empties the slot. In the plug-in's window, this is the X button.
- Ctrl+Up arrow and Ctrl+Down arrow: move the effect one slot earlier or later in the chain. This works the same way as dragging in the plug-in's window: the two effects swap places, and each keeps its on/off state and its settings. You hear where the effect ended up, for example "Gold Overdrive, slot 2, swapped with TS Overdrive", and the selection follows the effect.

Choosing an effect, amp or cab: press Enter on a slot, on "Amp" or on "Cab". A picker opens, like the gallery in the plug-in's window:

- **Choices:** a tree of UA's categories, for example "Distortion, 6" or "Modulation, 8". The current choice is selected, with its category open, and marked "current". For slots, an effect that's already in another slot of the section is marked, for example "in slot 2"; choosing it swaps the two slots.
- **Description:** UA's description of the selected choice, then its tags, which usually name the real gear it's based on.
- **Choose:** Enter chooses the selected item. On a category, Enter opens or closes it. The result is read back and spoken.
- **Cancel:** Escape closes the picker without changing anything.

Anywhere in the window:

- Ctrl+T: turns the tuner on or off. While it's on and you play, UAD Access says the note and how far off it is, for example "E 2, 12 cents flat", "A 2, 5 cents sharp" or "E 2, in tune". A new note is spoken right away; otherwise it speaks at most twice a second, and only when something changed. Tuner Mute Output, in the Tuner branch, silences the output while you tune.
- Ctrl+Shift+C: speaks the whole chain: the Pre-FX effects in order, the amp and cab, then the Post-FX effects, with "off" after any effect that's switched off. For example: "Pre-FX: TS Overdrive, Gold Overdrive off. Amp: Dream '65, 1x12 GB25. Post-FX: Studio EQ off, 1176 Compressor."

Every change is read back from the plug-in, and what you hear is the actual result.

### Automation slots (Paradise)

REAPER sees only about 50 of Paradise's controls as parameters. The other 544, every amp knob and every pedal knob, can't be automated directly. Paradise has 24 spare parameters for this, which REAPER lists as "Control 01" to "Control 24": each can carry one of those 544 controls. Once a slot carries a control, REAPER shows the parameter under that control's name, for example "Dream Volume", and you can automate it, MIDI-learn it in REAPER or reach it from OSARA's parameter list.

Open the Automation slots window with the "Automation slots..." button or Ctrl+M in the controls window. It has:

- **Slots:** the 24 slots, for example "Slot 1, Dream Volume, 3.5" or "Slot 2, empty". It opens on the first empty slot. Delete clears the selected slot.
- **Filter controls:** type part of a name, for example "dream" or "delay", to shorten the list below.
- **Controls that can go in a slot:** the controls with their current value.
- **Assign to slot:** puts the selected control in the selected slot. Enter does the same from the lists or the filter. You hear the result, for example "Slot 1: Dream Volume". A control can be in only one slot.
- **Clear slot:** empties the selected slot.
- **Close:** Escape does the same.

If you assign slots in UA's window, reopen the controls window to see them here.

## The Electra 88 tree

Electra 88's controls are grouped the way its window groups them, in signal order. Each top-level branch speaks its name; Amp also says the current amp model. The branches, in order:

1. **Piano:** how the piano responds and sounds before any effect: Sensitivity, Dynamics, Velocity Shape and S-Curve, Release Level, tuning (condition, stretch, tuning and master offset), keyboard and sustain pedal noises, the sustain pedal type, and what the mod wheel does.
2. **Pedals:** three pedal slots. Each slot says its number, its pedal and whether the pedal is off, for example "Slot 1, Wah, off", or "Slot 2, empty". Slot 1 holds a filter (Fil-Tron or Wah); slots 2 and 3 hold Chorus, Compressor, Flanger, Phaser, Spring Verb or Tape Echo. Inside a slot are that pedal's knobs, for example "Wah Speed, 80 %". For the Tape Echo, only the delay time in use appears: the note value when Tape Echo Sync is on, the time in milliseconds when it's off.
3. **Preamp:** the piano's own preamp and vibrato: Preamp Volume, Treble and Bass, and Vibrato Enable, Speed and Intensity.
4. **Amp:** says the current amp model: Direct, Suitcase, Rotary Speaker or Silver Double. Ctrl+Left and Ctrl+Right change it, and Enter opens a list of the models. Inside are Room Level and only the current model's controls, for example its microphone settings. Direct has none of its own.
5. **Studio:** the studio effects rack, after the amp and mics, in signal order: EQ, Compressor, Modulation, Delay and Reverb. Each one says whether it's on or off; Ctrl+Left and Ctrl+Right turn it on or off. Inside are its knobs, named without "Studio", for example "EQ Low Gain, +2.4 dB". EQ Post Comp, inside EQ, swaps the EQ and the Compressor, and the tree follows: with it on, Compressor comes first. Like the Tape Echo, the Delay shows only the time control in use.

    The studio Modulation is not the same as the modulation pedals. The pedals (Chorus, Flanger, Phaser) are stompboxes in front of the amp, each with its own knobs. The studio Modulation is one rack unit after the amp and mics, with a type (Chorus, Flanger, Phaser or Wow + Flutter) and the same knobs for every type.
6. **Output:** the output level.

Keys on a pedal slot, or on any of its pedal's knobs:

- Ctrl+Left and Ctrl+Right arrows: the previous or next pedal for this slot.
- Enter (on the slot itself): opens a list of the pedals this slot can hold. Electra has no descriptions of its pedals, so the Description box stays empty.
- Space: turns the slot's pedal on or off.
- Delete: empties the slot.
- Pedals can't be moved between slots (Ctrl+Up and Ctrl+Down say so): Electra's own window doesn't offer it, and slot 1 holds different pedals from slots 2 and 3.

Ctrl+Shift+C speaks the whole chain, for example "Pedals: Wah off, Phaser off, Compressor off. Amp: Suitcase. Studio: EQ, Compressor." Only the studio units that are on are named.

When you change a pedal, the amp model, or a delay's sync, the tree updates to show the right controls. Branches you opened stay open.

## The Waterfall B3 tree

REAPER already exposes Waterfall's playing controls (drawbars, vibrato, percussion, rotary speed). UAD Access adds two things: drawbar registrations you can read and set in one go, and the organ's setup controls, which REAPER can't reach at all. The branches, in order:

1. **Upper:** speaks the upper manual's registration, the nine drawbars from 16' to 1', in the groups organists use. For example "Upper, 8 8, 8 0 0 0, 0 0 0" is the registration usually written 88 8000 000. Inside are the nine drawbars.
2. **Lower:** the same for the lower manual.
3. **Pedal:** the two pedal drawbars, for example "Pedal, 8 4".
4. **Vibrato and Percussion:** vibrato on the upper and lower manuals, the vibrato and chorus setting (V-1 to C-3), and percussion on or off, volume, decay and harmonic.
5. **Tone:** the volume switch, Preamp Tone, the swell pedal and reverb.
6. **Rotary:** says ROTARY or DIRECT. Ctrl+Left and Ctrl+Right switch it. With the rotary speaker on, inside are its speed, volume, drive, microphone level and balance, the horn and drum microphones and their positions, pulley position, belt tension and mechanical noise. With DIRECT, these don't apply and aren't shown.
7. **Keyboard:** the keyboard split (with Split Key and Split Swap when the split is on), transpose for each manual, the MIDI channel of the upper, lower and pedal parts, and what the sustain pedal (CC64) does.
8. **Tuning and Noises:** master tune, the tuning offset, and the organ's noise floor, mechanical noise and key thuds.
9. **Output:** the output level.

Setting a whole registration: select Upper, Lower or Pedal in the tree, tab to "Type a value", type one digit from 0 to 8 per drawbar, and press Enter. For example `888000000` for the upper manual, or `84` for the pedals. Spaces and commas are ignored, so `88 8000 000` also works. You hear the new registration, read back from the organ. Each drawbar can still be changed on its own inside the branch.

Ctrl+Shift+C speaks the whole sound, for example "Upper 8 8, 8 0 0 0, 0 0 0. Lower 8 4, 8 0 0 0, 0 0 0. Pedal 8 4. Vibrato C-3, upper. Percussion 3rd, soft, fast. Rotary slow."

Waterfall's presets load from its preset files, like Electra's; search is by name.

## The Minimoog tree

REAPER exposes most of the Minimoog's knobs, but not 14 of its controls, some of which shape the sound: OSC Mod (modulation to the oscillators), OSC-3 Ctrl (whether oscillator 3 follows the keyboard; off turns it into a low-frequency source), the two modulation sources, the Input Source switch (External or Feedback, the classic trick of feeding the output back into the mixer), the velocity amounts, note priority, trigger mode, pitch-bend range and LFO tempo sync. The tree follows the front panel, with the names UA uses:

1. **Controllers:** Tune, Glide and its switch, Modulation Mix, Mod Source A and B, Mod Amount, and OSC Mod.
2. **Oscillators:** a branch for each oscillator with its octave and wave; oscillators 2 and 3 also have their tuning, and oscillator 3 its keyboard control switch.
3. **Mixer:** a branch for each source, saying whether it's on, for example "Oscillator 1, ON". Ctrl+Left and Ctrl+Right switch it. Inside is its level; External also has the Input Source switch, and Noise its colour.
4. **Filter:** cutoff, emphasis (Res), contour amount, the filter envelope, keyboard tracking (1/3 and 2/3) and filter modulation.
5. **Loudness:** the amp envelope and the Decay switch.
6. **LFO:** rate, wave and tempo sync.
7. **Keyboard and Velocity:** note priority, trigger mode, pitch-bend range, the three velocity amounts and the tuning offset.
8. **Output:** volume and power.

Ctrl+Shift+C speaks the patch, for example "Oscillators: 1 16' Saw, 2 32' Saw, 3 off. Mixer: Oscillator 1 10, Oscillator 2 10, External 0 feedback. Filter cutoff 5, emphasis 0.9305."

The Minimoog's presets load from its preset files, like Electra's; search is by name.

## The Topline Vocal Suite tree

Topline Vocal Suite is a chain of modules. REAPER can't switch most of them on or off (only Modulation, Delay, Reverb and FX Duck), and can't choose any style or type: analog circuit and tone, compression style, EQ curve, modulation, delay and reverb types. UAD Access shows the modules in processing order, as the plug-in's navigation bar does. Each says whether it's on, for example "Reverb, On"; Ctrl+Left and Ctrl+Right switch it. Inside are its controls, and some modules have parts with their own switch.

1. **Input:** Input Trim.
2. **Tune:** key, scale, speed, depth and reference, and **Custom Scale**: it says whether the custom scale is on (Ctrl+Left and Ctrl+Right switch it), and holds the 12 notes, C to B. Each note says "Allowed", "Removed" or "Ignored" (left uncorrected); Ctrl+Left and Ctrl+Right step through the three, or type the word in "Type a value". Unlike Vocal Tune, Vocal Suite has one setting per note for every octave.
3. **Shift:** pitch, formant, link, mix and mode (Live or Mixing).
4. **Analog:** circuit and tone, and its two parts, **Color** and **Saturate**, each with its own switch and amount.
5. **Dynamics:** its three parts, **Compression** (amount and style), **Gate** (threshold) and **De-Esser** (amount and solo), each with its own switch.
6. **EQ:** curve, scale, lows and highs, the filters, the boost and cut of each band, output gain, EQ-Dyn Swap, and its part **Air**, with its own switch.
7. **Modulation:** style, intensity and blend.
8. **Delay:** style, time, mix, feedback, width, modulation, filters and the send to the reverb.
9. **Reverb:** type, mix, length, predelay, filters and modulation.
10. **FX Duck:** how much the effects duck under the voice.
11. **Output:** Output Trim, Power and the tuning offset.

EQ-Dyn Swap, inside EQ, changes the order of the Dynamics and EQ modules; the tree follows it, so with the swap on, EQ comes before Dynamics.

Ctrl+Shift+C speaks the modules that are on, in order, with their main setting, for example "Tune C Chromatic. Shift. Analog Solid State, Flat. Compression Focused. Gate. De-Esser. EQ Full Range, with Air. Modulation Chorus. Delay Studio Tape, 1/4. Reverb Plate. FX Duck."

Topline Vocal Suite's presets load from its preset files, like Electra's; search is by name.

## The Topline Vocal Tune tree

REAPER exposes Vocal Tune's main correction controls. It can't reach the custom scale, which UA's window edits by clicking keys on a keyboard and which is stored as numbers that mean nothing when read aloud, nor the MIDI settings or the Live or Mixing mode. The branches:

1. **Correction:** key, scale, speed, sustain, natural mode and amount.
2. **Shift:** says whether shift is on; Ctrl+Left and Ctrl+Right switch it. Inside are mix, pitch, formant and formant link.
3. **Custom Scale:** says whether the custom scale is on; Ctrl+Left and Ctrl+Right switch it. Inside are Keyboard Mode and the two note lists:
    - **Allowed notes:** the notes the correction may move to. The list says its notes, for example "Allowed notes: C, D, E, F, G, A, B", or "all 12" or "none". Inside are the 12 notes, named as UA writes them (C, C#, D, D# and so on), each saying "allowed" or "not allowed".
    - **Ignored notes:** the notes left uncorrected (UA's "Ignore Note" keyboard mode). Each note says "ignored" or "corrected".
4. **MIDI:** MIDI input (Off, Repitch or Define Scale), latch, pitch wheel depth and octaves.
5. **Settings:** Live or Mixing mode, key finder, the reference pitch, power and the tuning offset.

Editing the custom scale:

- On a note: Space toggles it, Ctrl+Right puts it in the list, Ctrl+Left takes it out. The change applies to that note in every octave, and you hear the result, for example "F#, not allowed".
- On a list (Allowed notes or Ignored notes): tab to "Type a value", type the notes and press Enter, for example `C D E F G A B`. Sharps and flats can be typed as symbols or words: `C#` or `C sharp`, `Db` or `D flat`. `all` or `none` set every note. Typing replaces the whole list, so to add a single note to the current scale, toggle it in the list instead. You hear the new list.
- The custom scale only takes effect when Custom Scale is on.
- If you edited single octaves in UA's window, a note can differ between octaves; it then says "in some octaves", and the list names those notes separately. Changing that note from UAD Access sets it the same in every octave.

Ctrl+Shift+C speaks the main settings, for example "Key C, Chromatic, speed 40. Shift on. Custom scale off; allowed notes: all 12."

## Ravel and PolyMAX

These two are flat panels, grouped as on the instrument, with UA's names for the controls.

**Ravel Grand Piano:** REAPER only has volume, tone, mics and reverse mix. The branches:

1. **Sound:** volume, tone, mics, dynamics, highest dynamic and reverse mix.
2. **Reverb:** length and resonance to reverb.
3. **Pedal and Noises:** pedal type, pedal sound volume, key noise volume and silent note velocity.
4. **Settings:** polyphony, tuning and the tuning offset.

**PolyMAX Synth:** REAPER can't reach the arpeggiator, the modulation sources, the LFO shape and sync, the effect types, noise colour, voice panning or the playing setup. The branches:

1. **Voice:** polyphony, unison, note trigger mode, glide, voice panning, pitch-bend range and tuning.
2. **Arpeggiator:** says OUT or IN (off or on, as UA labels it); Ctrl+Left and Ctrl+Right switch it. Inside are its mode, rate and range.
3. **Oscillator 1** and **Oscillator 2:** shape, coarse and fine tune, and FM amount or sync.
4. **Mixer:** the two oscillators' and the noise's volume, and noise colour.
5. **Filter**, **Filter Envelope** and **Amp Envelope.**
6. **Modulation:** each modulation amount followed by its source (LFO or envelope), and the mod wheel's amount and destination.
7. **LFO:** rate, shape and sync.
8. **Mod FX:** says ON or OFF; inside are its type (phaser, flanger or chorus), rate and depth.
9. **Space FX:** type (delay, delay BPM, spring or hall), amount and its two parameters.
10. **Output:** master volume.

Ctrl+Shift+C speaks a short summary of each: for Ravel the volume, tone, dynamics, pedal and polyphony; for PolyMAX the oscillators, filter, arpeggiator and effects.

## The Opal tree

REAPER sees only 81 of Opal's 534 controls. Hidden are its modulation matrix, its two multi-segment envelopes, the gate sources and triggers, the oscillator wavetables, the filter routing, the effect types and the voice settings. The branches, as on Opal's panel:

1. **Voice:** polyphony, priority, trigger modes, glide, pitch-bend and vibrato range, tuning.
2. **Macros:** the four macros and their names, and the mod wheel and its name. To rename one, select its name, tab to "Type a value", type the new name and press Enter.
3. **Oscillator 1**, **Oscillator 2** and **Oscillator 3:** wavetable (Wavenum), shape, coarse and fine tune, keytrack, ensemble, and each one's extra: FM amount, AM amount and sync, or sub-oscillator.
4. **Mixer:** each oscillator's volume and which filter it goes to, and the noise.
5. **Filters:** the routing (series or parallel), then **Filter 1** and **Filter 2**, each with mode, slope, cutoff, resonance, envelope, LFO, key and velocity amounts.
6. **Amp Envelope**, **Filter Envelope** and **Aux Envelope:** attack, decay, sustain, release, velocity and gate source.
7. **LFO 1** and **LFO 2:** shape, rate, sync, trigger, phase, tilt and randomness.
8. **Multi-Seg 1** and **Multi-Seg 2:** one line each, for example "Multi-Seg 1, 4 segments, loop on, sync on. Enter to edit". Press Enter to open the Multi-Seg editor (below), where you edit its settings and segments. Each segment has a rate, a level (0 to 24, in semitone steps), a shape (UA's Curve: 0 is a straight line, the extremes make a step) and a gate (gate out, 0 to 100% of the segment, which can retrigger envelopes, LFOs and the other Multi-Seg). End is UA's Loop/End marker: the Multi-Seg plays segments 1 to End, then stops, or starts again when Loop is on.
9. **Sample and Hold:** trigger, the two sources and their mix.
10. **Modulation:** the 16 modulation slots. Each reads its routing in one line, for example "Mod 3, LFO 1 to FILTER1 CUTOFF, 25.0", with "via" and its amount when a second source scales it, and "off" or "muted" when it is; unused slots say "empty". Ctrl+Left and Ctrl+Right mute and unmute the slot, as the Mute button in UA's Matrix does. Inside are its source, amount (-100 to +100; negative inverts the modulation), offset (shifts the source up or down), Mod Via (a second modulator that scales the route's strength, for example velocity) with its amount, destination, and Enable and Order as UA stores them. Choose a source and a destination to set up a routing.
11. **Insert FX:** type and its three parameters.
12. **Output FX:** the routing, then **Output FX 1** and **Output FX 2**, each with type, amount and three parameters.
13. **Output:** master volume and pan.

Ctrl+Shift+C speaks a summary: the three oscillators, the filters, how many modulation slots are in use, and the effects.

### The Multi-Seg editor

Press Enter on "Multi-Seg 1" or "Multi-Seg 2" in the tree to open the Multi-Seg editor. It shows the whole Multi-Seg as a grid, the way OSARA reads envelope points, so you can work through the segments quickly:

- **Settings:** gate source (trigger), sync, speed, loop, end and release. Ctrl+Up and Ctrl+Down change the selected one.
- **Segments:** the grid. Each row is a segment, and Left and Right choose the column: Rate, Level, Shape or Gate. A row reads the current column first, for example "Segment 2 of 4, level 24 semitones, two octaves; rate 1/8, shape 50, gate 50%". The End segment says "end", and segments past End say "not played".
    - Up and Down move between segments and stay in the same column, so you can compare one value across the segments. Home and End go to the first and last segment.
    - Left and Right move to another column and say its name and value.
    - Ctrl+Up and Ctrl+Down (or Ctrl+Right and Ctrl+Left) change the current cell; add Shift for bigger steps. You hear only the new value, with its musical meaning for levels ("7 semitones, fifth") and its kind for shapes ("0, linear", "100, steps at the end").
    - F2 moves to "Type a value" with the current value, to type a new one; Enter applies it.
    - Ctrl+C copies the selected segment's four values, and Ctrl+V pastes them into another segment (also between Multi-Seg 1 and 2).
- **Type a value:** type a value for the current cell or setting and press Enter, for example `1/8` for a synced rate, `7` for a level or `50` for a gate.
- **Set for all segments:** gives every segment in use (1 to End) the current cell's value, for example all gates 50%.
- **End here:** makes the selected segment the last one.
- **Copy to Multi-Seg 2** (or 1): copies this Multi-Seg's settings and all its segments into the other one.
- **Load template...:** a menu of Opal's 13 ready-made shapes: Envelope ADSR and Complex; LFO Ramp Down, Ramp Up, Sine, Square and Triangle; Pump Fast, Medium and Slow; Sequence Acid, Stepped Major and Stepped Minor. They come from your installed Opal.
- **Summary** (or Ctrl+Shift+C in this window): for example "Multi-Seg 1: 4 segments, loop on, sync on, speed 1x, trigger FREE. Levels 12, 24, 12, 0."
- **Close:** Escape does the same.

When you change a value, you hear the new value, read back from Opal, and the row you're on updates at once.

## The Anthem tree

Anthem's panel as a tree, in the order of UA's manual: Oscillator 1 and 2 (each with its shape modulation; oscillator 2 also with its warp, sync or ring), Pitch Mod, Mixer, Filter (drive, cutoff, resonance, growl, then its modulation: envelope, LFO, key tracking, high pass and To HP), Filter Envelope, Amp Envelope, LFO, Voice (mode, legato, unison detune, glide, tuning and volume), Wheels (mod wheel, its destination and amount, pitch bend range), Chorus, Mod FX, Space FX and Sequencer. The effect parameters have the manual's names: Chorus Intensity, Mod FX Rate and Intensity, Space FX Time, and Space FX Feedback with Echo or Tone with the reverbs. It includes the controls REAPER can't reach: the voice mode, legato, the modulation sources, the LFO's sync and retrigger, and the effect modes. Its presets come from Anthem's preset files, so the Presets window lists them; saving a preset from UAD Access doesn't work yet.

The **Sequencer** is one line, for example "Sequencer, off, 16 steps, 1/16 note, forward. Enter to edit". Ctrl+Left and Ctrl+Right switch the sequencer on and off, and Enter opens the sequencer editor.

Ctrl+Shift+C speaks a summary of the whole synth: voice mode, oscillator shapes, filter, sequencer and effects.

### The sequencer editor

The same kind of window as Opal's Multi-Seg editor, for Anthem's 16-step sequencer. Following UA's manual, the sequencer always follows REAPER's tempo, and plays its steps when you hold a note.

- **Settings:** sequencer on or off, rate, direction (forward, reverse, ping pong 1 and 2, random), swing, gate scale (100% plays the gates as set; more makes every note longer, less shorter), retrigger (on: a played note starts at step 1; off: the steps follow REAPER's timeline while it plays), lane length link, and the pitch, gate and velocity lane lengths. Ctrl+Up and Ctrl+Down change the selected one.
- **Steps:** the grid. Each row is a step, and Left and Right choose the column: On, Note, Octave, Gate or Velocity. It starts on Note. A row reads the current column first, for example "Step 5 of 16, note +7, fifth; on, octave 0, gate 50%, velocity 96". A step that is off says "off" after its number.
    - **Note** is semitones from the note you play, -12 to +12, with the interval's name ("+7, fifth", "-5, fourth down"). **Octave** shifts it by up to three octaves. **Gate** is the note's length: 10%, 25%, 50%, 75%, 100% or legato (the next step doesn't retrigger the envelopes; for real legato also turn on Legato under Voice). **Velocity** is 1 to 127.
    - Space switches the selected step on or off.
    - Ctrl+Up and Ctrl+Down (or Ctrl+Right and Ctrl+Left) change the current cell, Shift for bigger steps. F2 types a value. Up, Down, Home and End move between steps, staying in the column.
    - Ctrl+C copies a step and Ctrl+V pastes it into the selected step.
    - With the lane lengths unlinked, each lane can have its own length, for polyrhythms. A row then has no "of 16", and a value whose lane doesn't reach that step says "not played".
- **Set for all steps:** gives every step in the lane the current cell's value, for example all gates legato.
- **Length here:** makes the selected step the last one. With the lanes linked (or on the On column) it sets all three lanes; unlinked, only the current column's lane.
- **Copy step** and **Paste step:** the same as Ctrl+C and Ctrl+V.
- **Summary** (or Ctrl+Shift+C in this window): for example "Sequencer on: 16 steps, 1/16 note, forward, swing 0%. Steps on: 1, 3, 5, 7. Notes 0, +7, +12, +7." Notes there include the octave.
- **Close:** Escape does the same.

## Meters

The meter keys (Ctrl+J and Ctrl+Shift+J in the controls window, or the two meter actions anywhere) read the plug-in's own meters over a moment and speak the highest value. Play audio through the plug-in first: with nothing playing, meters read silent or 0.

- For the supported plug-ins, levels are spoken in dB, for example "Output -12.0 dB", or "Output -12.0, -11.5 dB" when the two channels differ, with ", clipping" when the level reaches 0 dB. Paradise's gate is spoken as reduction, for example "Gate reducing 6.0 dB". Minimoog's overload light is spoken as on or off.
- For other UA plug-ins (channel strips, compressors, amps), UAD Access doesn't know each meter's scale yet. It speaks how far the needle or the lights are along the meter, as a percentage, for example "Output meter 40%". Clip and overload lights are spoken as on or off.

For gain reduction across a project, OSARA's Peak Watcher can't watch UA plug-ins: they don't report gain reduction to REAPER.

## When it can't find the plug-in

- **"No supported UA plug-in on the selected track":** select the track that has Paradise, Electra 88, Waterfall B3, the Minimoog, Ravel, PolyMAX, Opal, Topline Vocal Suite or Topline Vocal Tune, or focus its FX window. Other UA plug-ins aren't supported yet.
- **"Could not find the control connection":** the plug-in may still be loading. Wait a moment and try again.
- **Two copies of the same plug-in with identical settings:** UAD Access can't yet tell which is which. Change any control on the one you want, then try again.
