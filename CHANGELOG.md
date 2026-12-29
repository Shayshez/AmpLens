# Changelog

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
