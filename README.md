# AmpLens

A small floating window for **Fractal Audio FM9 and Axe-Fx III** that shows the real gear behind the models you're using: the amp, the drive pedal and the cab.

[![AmpLens next to FM9-Edit: see it in action on amplens.shezifi.com](docs/screenshot.jpg)](https://amplens.shezifi.com)

**[amplens.shezifi.com](https://amplens.shezifi.com)**: short clips of AmpLens at work, and the download.

Fractal gives its models made-up names, like *Angle Severe* or *Klone Chiron*. AmpLens reads the model from your unit over USB and shows what it's based on, with a photo: the original amp, channel and mode, the original cab, tubes and controls, the real pedal behind each Drive block, and the cab, speaker and mic behind each DynaCab.

- Floats next to FM9-Edit / Axe-Edit III, and can sit against the editor's side, match its height and scale with it, so it looks like part of the editor.
- Shows Amp 1-2, Drive 1-3 and Cab 1-2 on the FM9 (more on the Axe-Fx III), and NAM Player blocks. Pick which ones with the buttons at the top.
- Updates when you change preset, scene or channel, and when you change a model in the editor.
- Covers all 336 amp models, 87 drive models and 66 DynaCabs in the current FM9 firmware.
- Suggests what to try with each amp: the DynaCab and factory IRs that match its original cab (with the bank and numbers to look for in the cab picker), and drives that pair well with it.
- Names the IRs of a Cab block in Legacy mode: factory, Legacy and user banks.
- One click to the model's section on the Fractal Wiki, plus forum, video and photo search.

> **Status: experimental.** Tested on an FM9 with a Mac and with Windows 11, alongside FM9-Edit on both. Axe-Fx III users have reported in too: reports are welcome. Fractal doesn't document how to read model names, so AmpLens uses messages the community worked out (see [How it works](#how-it-works)), and a firmware update could break it. AmpLens only *reads* from your unit: it never changes presets or settings. One catch: see [Scene Revert](#scene-revert) below.
>
> **FM3: experimental.** The FM3 doesn't show up as a USB MIDI device: it connects as a USB serial port (through Fractal's FM3 driver, which comes with FM3-Edit). AmpLens talks to it that way, but the FM3 can't talk to AmpLens and FM3-Edit at the same time. So AmpLens uses the FM3 only while FM3-Edit is closed, and lets go of it on its own as soon as FM3-Edit opens. The FM3 doesn't announce changes made on the unit, so a model you change with the FM3's knobs shows up at the next preset or channel change, or when you press Refresh (Cmd+R). Thanks to the testers on the Fractal forum whose recordings made this possible.

## Install

What's new in each version: see the [changelog](CHANGELOG.md).

Download the latest build from the [Releases](../../releases) page.

Runs on macOS 10.15 (Catalina) or later, and on Windows 10 or 11. Catalina support is new: reports are welcome.

AmpLens tells you when a new version is out: at startup it asks GitHub for the latest release (turn that off, or include betas, in Settings > Other), and Settings > About has a Check for updates button. It never downloads or installs anything by itself.

The builds aren't signed with an Apple or Microsoft developer certificate, so the first launch shows a warning:

- **macOS:** right-click AmpLens.app, choose **Open**, then **Open** again. If macOS says the app is damaged, run `xattr -dr com.apple.quarantine /Applications/AmpLens.app` in Terminal.
- **Windows:** in the SmartScreen dialog click **More info**, then **Run anyway**.

## Build it yourself

**macOS, the easy way:** double-click `Build AmpLens.command`. It installs what's needed (Xcode Command Line Tools, Rust, the Tauri CLI), builds the app and copies it to Applications. The first build takes a few minutes.

**By hand:** you need [Rust](https://rustup.rs) and the Tauri CLI:

```bash
cargo install tauri-cli --version "^2" --locked
```

Plus, per platform:

- **macOS:** Xcode Command Line Tools (`xcode-select --install`).
- **Windows:** Microsoft C++ Build Tools ("Desktop development with C++") and the WebView2 runtime, which Windows 10/11 already have.

Then:

```bash
git clone https://github.com/<you>/AmpLens.git
cd AmpLens
cargo tauri dev      # run it
cargo tauri build    # make an installable app (in target/release/bundle)
cargo test --workspace
```

## Using it

1. Connect the FM9 or Axe-Fx III over USB and start AmpLens. The dot turns green when it finds the unit.
2. Pick a preset. The window shows the real amp, drives and cab.
3. The buttons under the preset name choose what to show: amps, drives and cabs, by number. Dimmed numbers aren't in the current preset. **AUTO** shows the blocks that are on instead (not bypassed), and follows preset, scene and channel changes. Double-click a block button to go to its card.
4. The refresh button (or **Cmd+R**) reads the models again.
5. The gear opens the settings, in four tabs:
   - **Unit**
     - **Ask the unit:** on by default. Turn it off for *listen only*: AmpLens then sends nothing.
     - **Read on scene / channel changes:** on by default. When a scene switches a block to a channel AmpLens hasn't seen yet in this preset, it asks for that channel's model. Channels it has already seen are shown from memory. See [Scene Revert](#scene-revert).
     - **Check channel / bypass every:** how often to check (default 1 second).
     - **MIDI port:** auto-detect, or choose the port by hand.
   - **Cards:** what each card shows (original cab, suggested DynaCab, factory IRs, tubes, tonestack, controls, drives to try). The rest is under **More**.
   - **Window:** Keep window on top, Come up with the editor, following the editor's window, Minimize with the editor, and collapsing: see [Next to the editor](#next-to-the-editor).
   - **Other:** Show MIDI log, **NAM library**, and **Demo**, which previews the window without a unit.

### Next to the editor

AmpLens can follow the FM9-Edit (or FM3-Edit, Axe-Edit III) window: take its height, sit against its right edge (or its left edge if there's no room), and move with it. It only moves when the editor moves or changes size, so moving AmpLens yourself isn't undone.

The editor zooms its whole window when you resize it, and AmpLens can do the same: set the editor to its natural size (the 1:1 button at the top of its window), click **Calibrate** in the settings, and turn on **Scale with the editor**.

With **Come up with the editor** (and Keep window on top off), AmpLens stays above other windows only while you're in the editor or in AmpLens, and goes behind the app you switch to.

With **Minimize with the editor**, AmpLens goes to the Dock (or taskbar) when you minimize the editor, and comes back with it.

The button at the top collapses AmpLens to a thin strip that shows the blocks and the amp's name; click the strip to open it. With **Auto-hide**, it collapses a few seconds after the mouse leaves it and opens when you hover over the strip. With **Open on preset change**, it opens for a few seconds when you change preset.

AmpLens reads only the editor window's position and size, never what's in it, and needs no special permission for that.

### Load a DynaCab

Off by default. With **Let AmpLens change the Cab block** on (Settings > Unit), amp cards get a **Load** button next to the suggested DynaCab. It puts that cab in the first Cab block: in cab slot 1, and in slot 2 too when the preset uses it, each slot keeping its own mic (many presets pair two mics on one cab). **Undo** puts back the cabs and mics that were there. A Cab block in Legacy IR mode is switched to DynaCab first, and Undo switches it back to the IRs it had (the unit keeps them). Only the preset you're playing changes: nothing is saved unless you save the preset. With the setting off, AmpLens only reads from the unit.

### NAM captures

For NAM Player blocks, AmpLens shows the capture's name, and, if the capture is in one of your NAM folders, the gear it captures, who made it, whether it's amp only or amp + cab, and a photo.

In the settings, under **NAM library**, add the folders where you keep your `.nam` files. AmpLens reads the metadata inside each file (it doesn't rely on file names) and uses the nearest photo: one in the capture's own folder, or in a folder above it. Packs that come with a photo, or where you've put one in the pack folder, get it for every capture inside. You can also drop or paste a photo onto any NAM card, as with amps. Photos follow the capture's name, not the slot, so loading a different capture into a slot (or auditioning one in the TEMP slot) shows the right photo.

### Scene Revert

**Keep Scene Revert on** in your unit's settings (Setup > Global > Config) when using AmpLens. With Scene Revert off, a model query that arrives right after a scene change can undo scene edits you haven't saved yet. If you prefer to keep Scene Revert off, turn off *Read on scene / channel changes* in AmpLens. Cards on channels it hasn't read yet will then ask you to press Refresh, and Refresh itself is the only thing that sends a model query outside a preset change.

### Photos

AmpLens comes with a photo for most models. To add or replace one:

- Drag an image onto a card (a file from Finder, or an image straight from a web page).
- Or copy an image in the browser (right-click → *Copy Image*) and press **Cmd+V** with the mouse over the card.

The photo button at the top opens the **photo manager**: every amp, drive and cab in one list, with search. From there you can search Google for a photo, paste one, drag a photo from one row to another, hide a photo, or go back to the default. Your own photos are saved in the app data folder and survive rebuilds.

**More** on each card opens the details (DynaCab, controls, tonestack), notes and tips from the guides, and links.

**Suggest an improvement:** the speech-bubble button in a card's header asks what it's about (a better photo, a cab or IR for the amp, something wrong, an idea), then opens a short form in your browser with the model and your choice already filled in. *Suggest* under a photo goes straight to a photo suggestion. Send a better photo, the cab or IR you'd pair with an amp, a correction, or an idea. It goes to the developer by email, no account needed, and the good ones go into the next version for everyone.

### Running next to FM9-Edit

- **macOS:** several apps can use the same USB MIDI device at the same time, so AmpLens and the editor run together.
- **Windows:** many MIDI drivers let only one app open a port at a time. If AmpLens can't open the port while the editor is running, that's the reason.

## How it works

Fractal units speak MIDI SysEx over USB.

| Message | What AmpLens uses it for | Source |
|---|---|---|
| `0x13` status dump | which blocks are in the preset, their channel and bypass state (checked every second) | Fractal's *Axe-Fx III MIDI for Third-Party Devices* |
| `0x0D` patch name | the preset name | same document |
| `0x01 0x10` get parameter with display text | asks for a block's model (Amp type is parameter 10 on the FM9 and parameter 0 on the Axe-Fx III; Drive type is parameter 0). The NAM Player's capture name is parameter 10 on the FM9 and, it seems, 0 on the Axe-Fx III. If the answer is a setting rather than a model or capture name, AmpLens tries the next likely parameter and remembers which one this unit uses | undocumented; worked out by the community |
| `0x01 0x09` | the unit announces on its own that a parameter changed, with its new value | undocumented; found with `fractal-probe` |
| `0x01 0x1A` | sent while the editor reads a block; includes the model's display name | undocumented; found with `fractal-probe` |

Asking for a block's model makes that block glitch briefly in the audio, and with Scene Revert off it can undo unsaved scene edits. So AmpLens asks only when something changes anyway: a new preset, a channel it hasn't seen yet in this preset (optional), or Refresh. It remembers each channel's model, and picks up model changes made in the editor by listening to `0x09` and `0x1A`, without asking.

Example query for the FM9 (device ID `0x12`), Amp 1 (block `0x3A` = 58), parameter 10:

```
F0 00 01 74 12 01 10 00 3A 00 0A 00 <checksum> F7
```

The reply carries the block and parameter numbers, a 32-bit float value, and the display text packed into 7-bit bytes. For list parameters the text is the index into the unit's list of model names. That list's order differs between units and firmware versions, so AmpLens uses its bundled FM9 list only when the unit's list has the same length on an FM9. Otherwise it learns the names from the unit: the editor's *Refresh after New Firmware* sends every name in order (`0x01 0x1F`), and each time the editor reads a block, the unit sends that model's name and value (`0x01 0x1A`). Learned lists are saved in the app data folder. The protocol code is in [`crates/fractal-sysex`](crates/fractal-sysex), with tests built from real FM9 messages.

### fractal-probe: see what the unit sends

A small terminal tool for testing and for working out more of the protocol (also for other units, like the AM4):

```bash
cargo run -p fractal-probe -- ports    # list MIDI ports
cargo run -p fractal-probe -- listen   # print every SysEx message the unit sends (sends nothing)
cargo run -p fractal-probe -- amp 58   # ask once for Amp 1's model
cargo run -p fractal-probe -- status   # ask for the block status dump
```

On a Mac, `Probe FM9.command` records `listen` to `probe-log.txt`.

## The data

- [`data/amps.json`](data/amps.json), [`data/drives.json`](data/drives.json), [`data/cabs.json`](data/cabs.json): what each model is based on, plus cab, tubes and controls.
- `data/*_types.json`: the unit's lists of model names, in order.
- [`ui/wiki_amps.json`](ui/wiki_amps.json): each amp's section on the Fractal Wiki *Amp models* page.
- [`data/factory_cabs.json`](data/factory_cabs.json): the Factory 1, Factory 2 and Legacy cab banks by slot, from the Fractal Wiki's *Cab models* page (made with `tools/import_factory_cabs.py`, which also picks the factory IRs to try for each amp).
- [`ui/families.json`](ui/families.json): the channels of each real amp, which share a cab and a photo (made with `tools/import_families.py`).
- `ui/img/`: photos, notes and tips.

Names are matched loosely (case and punctuation don't matter). **Fix or add entries without rebuilding:** in the settings, click *Open data folder* and create `amps.user.json` (or `drives.user.json`, `cabs.user.json`) in the same format. Its entries override or add to the built-in list.

**Contributing:** corrections, new models after firmware updates, and reports from FM3, Axe-Fx III, AM4 and Windows users are all welcome, through the Suggest button on a card, or as issues or pull requests.

## Credits

- Amp data, notes and tips from the *Essential Amplifier Library Guide v1* by Clayton Welch (Audio Freqs), which itself draws on Yek's guides, the Fractal Audio Wiki and the Fractal forum.
- Drive data, descriptions and tips from *Yek's Guide to the Fractal Audio Drive Models* by Alexander van Engelen (Yek). Drives added after the guide are from Fractal's firmware release notes and the Fractal forum.
- "Drives to try" on the amp cards: from a sheet Priyan Perera compiled with Claude from Yek's guides. Pairings taken from the drive guide are marked as such; the rest are suggestions.
- DynaCab, speaker and mic information from the *FAS Cab Guide V1* (Audio Freqs).
- Factory and Legacy cab names and descriptions from the Fractal Audio Wiki's *Cab models* page.
- Which channels belong to the same amp: from Priyan Perera's amp sheet.
- How to set a parameter on the unit (the Load button): from the open-source [ForgeFX](https://github.com/jtbgroup/forgefx-midi) project (Apache 2.0), checked against a capture of FM9-Edit.
- Wiki links point to the community-maintained [Fractal Audio Wiki](https://wiki.fractalaudio.com).
- The `0x01 0x10` message format was worked out by the Fractal community, as used in [AxeRecall](https://github.com/kashbi/AxeRecall) and AxeControl. AmpLens is an independent implementation and contains none of their code.
- Built with [Tauri](https://tauri.app) and [midir](https://github.com/Boddlnagg/midir).
- The name in the top bar is set in [Audiowide](https://fonts.google.com/specimen/Audiowide) by Astigmatic, under the SIL Open Font License (`ui/fonts/Audiowide-OFL.txt`).

### About the photos

The photos are small thumbnails, included only to help identify the gear a model is based on. They come from the guides above and from the web, and they belong to their photographers and owners. If you own a photo and want it credited differently or removed, please open an issue and it will be taken care of promptly.

## Disclaimer

AmpLens is an independent project. It is not affiliated with, endorsed by or supported by Fractal Audio Systems. *Fractal Audio*, *Axe-Fx*, *FM9*, *FM3*, *AM4*, *Axe-Edit* and *FM9-Edit* are trademarks of Fractal Audio Systems. Amplifier, pedal and cab brand and model names belong to their owners and are used only to describe what a model is based on. The software is provided as-is (see the license). Keep a backup of your unit made with Fractal-Bot, as you would with any third-party tool.

## License

The code is MIT licensed. Created by Shay Shezifi · [Synthesis Guru](https://synthesis.guru) · [Plum Audio](https://www.plum-audio.com).
