# Changelog

## 0.3.2 (2 January 2027)

### New
- **Tells you when a new version is out.** At startup AmpLens asks GitHub for the latest release and shows a bar with a Download link when there's a newer one. Close the bar to hide that version. Settings > About has a Check for updates button. In Settings > Other you can turn the startup check off, or ask to hear about beta versions too. Nothing is downloaded or installed without you.
- **Suggest an improvement:** a speech-bubble button in each card's header opens a short form on amplens.shezifi.com with the model filled in, for a better photo, a cab or IR to pair with an amp, a correction, or an idea. No account needed; nothing is sent until you send the form.
- **About** (Settings > About): the version, the unit and computer (with a button that copies them for a bug report), quick help, and links to the README, the latest version, what's new and reporting a problem.
- **Load a DynaCab** (thanks to Priyan Perera; off by default, Settings > Unit > Let AmpLens change the Cab block): a Load button next to the suggested DynaCab puts it in the first Cab block: in cab slot 1, and in slot 2 too when the preset uses it, each slot keeping its own mic. Undo puts back the cabs and mics that were there. A Cab block in Legacy IR mode is switched to DynaCab first, and Undo switches it back to its IRs. Only the preset you're playing changes; nothing is saved. This is the first thing AmpLens can change on the unit; with the setting off it only reads, as before. The message layout comes from the open-source ForgeFX project and matches a capture of FM9-Edit.
- **Go to a card:** double-click a block button (or click a group's icon) to scroll to that card; a folded card opens, a hidden one is shown.
- **Fold cards** (thanks to Priyan Perera): click a card's header to fold it to its name, Option/Alt-click to fold all cards of that kind, or use the button next to AUTO to fold or open them all.
- **AUTO button** (thanks to Blee9898): shows the cards of the blocks that are on, and follows preset, scene and channel changes, instead of the blocks you picked. Click a block number to go back to picking them yourself.
- **Next to the editor** (Settings > Window, off by default). AmpLens can take the height of the FM9-Edit, FM3-Edit or Axe-Edit III window, sit against its side and move with it. It can also scale with the editor: FM9-Edit zooms its whole window when you resize it, and AmpLens follows (set the editor to 1:1 and click Calibrate first).
- **Collapses to a thin strip** at the editor's side: the button at the top, or Auto-hide (collapses when the mouse leaves, opens on hover). The strip shows the blocks and the amp's name. Open on preset change shows AmpLens for a few seconds when you change preset.
- **Minimize with the editor** (Settings > Window): when you minimize the editor, AmpLens goes to the Dock (or taskbar) with it, and comes back when the editor does.
- **Come up with the editor** (Settings > Window): with Keep window on top off, AmpLens stays above other windows while you're in the editor, and goes behind the app you switch to, like a part of the editor.
- **Choose what the cards show** (Settings > Cards): the original cab, the suggested DynaCab, factory IRs, tubes, tonestack, controls and drives to try can each go on the card or under More. Settings is now split into Unit, Cards, Window and Other.
- **Factory IRs to try.** Amp cards suggest factory and Legacy IRs that match the amp's original cab (by size, brand, speakers and name), with the bank and numbers to look for in the editor's cab picker. Click to copy the name; all suggestions are under More.
- **Legacy IR cabs are named.** A Cab block in Legacy mode shows each IR's name, its bank and number (as in the editor's cab picker) and what the real cab is, for the Factory 1, Factory 2 and Legacy banks. User IRs show their bank and number. From the Fractal Wiki's cab list.
- **Channels of the same amp go together** (thanks to Priyan Perera). The Fractal Wiki often lists the cab only for one channel of an amp; now every channel shows it, with a note saying which channel it came from. All channels of an amp also share one photo, and a photo you give one channel shows on all of them. The groups come from Priyan's amp sheet.

### Changed
- **The key facts have their own colour** (thanks to Priyan Perera): the original cab is orange and the suggested DynaCab yellow, so they're easy to spot.
- **The "No photo" button is gone**: with the photo library as it is now, replacing a photo (paste or drop) makes more sense than hiding it. A photo hidden before stays hidden until you click Reset.
- **Looks like FM9-Edit.** The editor's greys and block colours, black value fields, square corners, and the channel shown as A B C D with the active one lit. The block buttons look like the blocks in the editor's grid (thanks to Priyan Perera for the idea). A black top bar holds AmpLens's name and buttons, and on a Mac the title bar looks like the editor's too, so the two line up when AmpLens sits next to it.
- **A new app icon**: an amp head with a magnifying glass over one of its knobs, in FM9-Edit's yellow. A small version sits in the top bar, next to the name, now set in the Audiowide font.
- **Icons instead of labels** on the amp card (cab, DynaCab, tubes...), each with a tooltip.
- **Photos trimmed to the gear.** Plain margins around amp, drive and cab photos are cut away, so the gear fills the frame.
- **Fractal's own models** (FAS amps and drives) show a generic amp head or pedal with the Fractal logo, so their cards keep the same proportions as the others.

### Fixed
- **The cab card showed an old IR number under a DynaCab.** After Load switched a Cab block from Legacy IR to DynaCab, each DynaCab still showed the Legacy bank and number it replaced.
- **Windows: AmpLens sits right against the editor and matches its height.** Windows adds invisible borders around a window; AmpLens now lines up its visible edge, so there's no gap and the bottoms line up.
- **FM9-Edit showed Legacy IR numbers one lower while AmpLens was open.** AmpLens asked the unit for the IR number, and the unit's answer to that question counts from 0 and then sticks: FM9-Edit's next read showed #194 for #195 (the IR itself never changed). AmpLens no longer asks for IR numbers; it takes them from the editor's own reads and from changes. Found with a MIDI capture by Shay.
- A drive's controls tooltip said "of the real amp"; it now says "pedal".
- **NAM capture names on the Axe-Fx III.** The Axe-Fx III keeps the capture name in a different parameter from the FM9, so AmpLens showed the Bass knob ("5.00") as the name. It now looks for the right parameter and remembers it (thanks to Blee9898).
- **Runs on macOS 10.15 (Catalina).** AmpLens used to require macOS 11.
- **A unit switched on after AmpLens opened is now found on a Mac.** Before, AmpLens could keep saying no unit was connected until it was restarted.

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
