# Changelog

## 0.3.2-beta.2 (1 January 2027)

### Changed
- **Photos trimmed to the gear.** Plain margins around amp, drive and cab photos are cut away, so the gear fills the frame. The photos keep their own backgrounds.
- **Fractal's own models** (FAS amps and drives) show a generic amp head or pedal with the Fractal logo, instead of the small logo alone, so their cards keep the same proportions as the others.
- **Looks closer to FM9-Edit.** Graphite panels, black value fields, square corners, the channel shown as A B C D with the active one lit, and block colours closer to the editor's (amp gold, drive red, cab grey), in the editor's own greys.
- **Channels of the same amp go together** (thanks to Priyan Perera). The Fractal wiki often lists the cab only for one channel of an amp; now every channel shows it, with a note saying which channel it came from. All channels of an amp also share one photo, and a photo you give one channel shows on all of them. The groups come from Priyan's amp sheet.
- **Block buttons look like FM9-Edit's blocks** (thanks to Priyan Perera): amp, drive and cab in the editor's colours, with a light frame and the editor's icons. The block that's showing is lit yellow, like the selected scene.
- **Choose what the cards show** (Settings > Cards): the original cab, the suggested DynaCab, tubes, tonestack, controls and drives to try can each go on the card or under More. Settings is now split into Unit, Cards and Other.
- **Legacy IR cabs are named.** A Cab block in Legacy mode now shows each IR's name, its bank and number (as in the editor's cab picker) and what the real cab is, for the Factory 1, Factory 2 and Legacy banks (from the Fractal wiki's cab list). User IRs show their bank and number.
- **Factory IRs to try.** Amp cards suggest factory and Legacy IRs that match the amp's original cab (by size, brand, speakers and name), with the bank and numbers to look for in the editor's cab picker. Click to copy the name; all suggestions are under More. Made by tools/import_factory_cabs.py from the Fractal wiki's cab list.
- **Follows the editor's window** (Settings > Other, both off by default): match the height of the FM9-Edit, FM3-Edit or Axe-Edit III window, and stick to its side. AmpLens follows when the editor moves or changes size.
- **Merging your photos** ("Merge my photos.command") now also moves each merged photo into AmpLens's photos/Merged folder, so the project's copy shows. Nothing is deleted.

### Fixed
- **Opens on macOS Catalina (10.15).** The 0.3.2-beta.1 test build stopped at launch there ("Library not loaded: UniformTypeIdentifiers", a part of macOS that arrived in macOS 11).
- **A unit switched on after AmpLens opened is now found on a Mac.** Before, AmpLens could keep saying no unit was connected until it was restarted.

## 0.3.2-beta.1 (1 January 2027)

### Changed
- **macOS 10.15 (Catalina) and later.** AmpLens used to require macOS 11. This test build lowers that to Catalina, for users on older Macs.

## 0.3.1 (31 December 2026)

### New
- **Drives to try.** Each amp card now suggests drives that pair well with it: the main one highlighted, a few alternatives, and a usage tip under More. Hover a drive to see the pedal it's based on. Pairings from Yek's drive guide say so; the rest are marked as suggestions. From a sheet Priyan Perera built on Yek's guides.

### Changed
- **DynaCab on the amp card.** The DynaCab that matches the real amp's cab now shows next to it as “Try DynaCab”, without opening More. It's outlined to show it's a suggestion, not the cab in your preset.

## 0.3.0-beta.1 (31 December 2026)

### New
- **FM3 support (experimental).** The FM3 connects as a USB serial port rather than a MIDI device, and AmpLens now talks to it that way, on Mac and Windows. It can't share the FM3 with FM3-Edit, so it uses the FM3 only while FM3-Edit is closed and steps aside as soon as FM3-Edit opens. The FM3 keeps the amp type in parameter 6. Thanks to DropD_SG, Flopro and the other FM3 owners who sent recordings.

### Fixed
- **NAM captures dropped into the TEMP slot now show up right away.** The unit doesn't announce a capture that FM9-Edit uploads, so the card kept showing the previous one until the block was turned off and on. AmpLens now notices the upload and asks the NAM blocks once it's done.

## 0.2.1 (30 December 2026)

### New
- **Who plays it.** A new link under More on amp, drive and NAM cards searches Equipboard for the real gear (brand and model only), where the community lists the artists known to use it, with a source for each.
- **Undo for photos.** Reset and No photo show an Undo button for a few seconds. Removed or replaced photos are no longer erased: the last one for each model is kept in the Deleted folder inside AmpLens's photos folder.
- **Copy names.** Amp, drive, cab and NAM names and details in the cards can now be selected and copied.

### Fixed
- **Fewer audio gaps when changing presets.** Asking a block for its model makes a short gap in the sound. AmpLens now remembers every preset and channel it has read, also after a restart, so it asks only the first time. With FM9-Edit open, amps aren't asked at all: the editor reads them itself and AmpLens uses its answers. Drives, cabs and NAM are asked right away, so their gap lands together with the preset change, and Legacy IR cabs get one question instead of five. A new setting, “Read drives, cabs and NAM on preset changes”, turns those questions off: their cards then wait until you click Read it now.
- **Axe-Fx III amp names on newer firmware.** The Axe-Fx III (firmware 32 and later) keeps the amp type in parameter 0, not parameter 10 like the FM9, so the card showed a setting instead (for example “1000.0 pF”). AmpLens now asks parameter 0 on the Axe-Fx III. If a unit answers with a setting instead of a model, AmpLens tries the other parameter right away and remembers which one works, and as a last resort learns it when the editor reads the block. Thanks to [AxeRecall](https://github.com/kashbi/AxeRecall) for showing where the Axe-Fx III keeps it. Name lists learned by earlier versions are relearned.

## 0.2.0

### New
- **NAM Player blocks.** AmpLens shows the capture loaded in each NAM Player block (FM9: NAM 1 and NAM 2), including the TEMP slot.
- **NAM library.** In the settings, add the folders where you keep your `.nam` files. AmpLens reads the metadata inside each file and shows the gear it captures, who made it, and whether it's amp only, amp + cab or a full rig. It also uses the photo kept in the capture's folder or a folder above it, so a pack with one photo gives that photo to every capture inside. Photos follow the capture's name, not the slot.
- **Photo suggestions for NAM captures.** When a capture has no photo, AmpLens suggests the photo of a matching amp: one loaded in the same preset, or the closest match by name (AC30TB → Class-A 30W TB, TrainWreck → Wrecker Express). One click copies it.
- **Reorder the block types.** Drag a group in the button row (amps, NAM, drives, cabs) onto another to change the order of the buttons and the cards. NAM comes right after the amps by default.

### Fixed
- **Wrong model names on the Axe-Fx III** (and any unit or firmware whose model list differs from the FM9's). The unit sends a model as its position in its own list, and AmpLens turned that into a name using the FM9's list. Now the bundled list is used only when it matches the unit's, and otherwise AmpLens learns the names from the unit itself: from the editor's *Refresh after New Firmware* (every name at once), or one at a time whenever the editor reads a block. Until a name is learned, the card says so instead of showing a wrong one.
- **Unsaved scene edits could be lost.** A model query that arrived right after a scene change could undo scene edits you hadn't saved (when Scene Revert is off). AmpLens now remembers each channel's model and only asks about a channel it hasn't seen yet in the preset. A new setting, *Read on scene / channel changes*, turns even that off. See the Scene Revert section in the README.
- One model read on connect instead of two (fewer short audio glitches).

### Changed
- The README now says the FM3 isn't supported yet. It doesn't show up as a USB MIDI device, so AmpLens can't find it.

## 0.1.0

First public release.

- Floating window next to FM9-Edit that shows the real amp, drive pedal and cab (DynaCab, speaker and mic) behind the models in the current preset, with photos.
- All 336 amp models, 87 drive models and 66 DynaCabs in the current FM9 firmware.
- One click to each amp's section on the Fractal Wiki, plus forum, video and photo search.
- Follows preset, scene and channel changes, and picks up model changes made in the editor without asking the unit.
- Photo manager: search, drag, paste, Google image search and copying the real gear's name.
