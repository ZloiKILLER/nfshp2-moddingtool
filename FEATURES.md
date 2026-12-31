# Features

What the NFSHP2 Mod Tool 0.19 can change, page by page. What you change goes into the game when you press **Save to
game**, and any change can be undone. The first change of a file keeps the disc's version as `<file>.orig`, and
**Restore original** puts it back. Later saves keep the versions they replace as well (the last 5 of each file), and
[My changes](#my-changes) puts any of them back.

| Section | Page | What you change | Game files |
|---|---|---|---|
| Home | | where to start: repaint a car, replace a model, speed and handling, add music, install a mod, make your own | |
| Cars | [Cars](#cars) | one car on one page: skins and colours, model, physics, engine sound, its name and figures in the menus | `CARS\<CAR>\GEOMETRY.geo`, `CARS\TEXTURES.tex`, `GLOBAL\GLOBALB.BUN`, `SOUND\`, `LANGUAGES\` |
| | [From Underground](#from-underground) | a car of NFS Underground in place of an HP2 car | the same files |
| Tracks | [Tracks](#tracks) | track models, through OBJ, and pictures, with a viewer of four views | `TRACKS\TRACKB<nn>.BUN`, the track's `.tex` files |
| People & things | [People & things](#people--things) | the menus' and the race's models, the drivers, the dashboards, through OBJ | `FRONTEND\FRONTB.BUN`, `GLOBAL\INGAMEB.BUN`, `GLOBAL\CHARACTERSA.geo`, `CARS\<CAR>\DASHGEOM.geo` |
| Texts & menus | [Texts](#texts) | every text, in six languages | `LANGUAGES\FE_<LANGUAGE>.lang` |
| | [Menu screens](#menu-screens) | where things are on the menus and how they look | `FRONTEND\FRONTB.BUN`, `GLOBAL\GLOBALB.BUN`, `GLOBAL\INGAMEB.BUN` |
| | [Pictures](#pictures) | any picture of the menus, the HUD and the other shared files, through PNG | `.tex` and `.BUN` files |
| Sound & movies | [Music](#music) | the Jukebox's tracks: add, remove, reorder, replace, from WAV, MP3, OGG, FLAC or AIFF | `SOUND\JUKEBOXM.JBC` |
| | [Sounds](#sounds) | effects, engines, speech, through WAV | `SOUND\` |
| | [Movies](#movies) | intro and menu movies, from any video, with a player | `MOVIES\` |
| Changes & mods | [My changes](#my-changes) | puts back any earlier version of a changed file | every file the program changed |
| | [Mods](#mods) | your changes as one `.hp2mod` file; install and remove | the mod's files |
| | [Disc image](#disc-image) | a PS2 disc image with your changes | a new `.iso` |
| Settings | [All files](#all-files) | nothing: shows every file and whether the game uses it | everything under `data\` |

## Saving

- Everything you change, on any page, waits in one bar at the bottom of the window: "Not saved: skin 2 of BMW M5,
  physics of Lotus Elise". You see it at once on every page, before it is in the game.
- **Save to game** writes all of it together: every file, or none if something is in the way (the game is running, a
  folder that Windows guards). A save that fails says why and keeps your changes waiting.
- **Discard changes** drops what waits. Ctrl+Z and Ctrl+Y undo and redo. On My changes each one can be opened or dropped
  alone.
- Closing the window or opening another game asks first when something is not saved.
- Installing or removing a mod and **Restore all originals...** act at once, after a question.

## The window

- The side menu has the sections; a section's pages are the tabs at the top. It folds to a strip of icons (Ctrl+B).
  Ctrl+PgUp and Ctrl+PgDn go through every page.
- **Filter** (Ctrl+F) narrows a page's list.
- **Search** (Ctrl+K): type part of a name to go to a page, a car, a track, a picture, a sound, a model, a menu screen or
  a movie, or to run a command.
- **Drop files** on the window: a mod installs; an OBJ goes to the car, track or model in view; PNGs to the pictures;
  WAVs to the sounds in view; music files to the Jukebox; a video to the chosen movie; a JSON to the car's physics; a table
  to Texts; a disc image or a game's folder opens.
- **Settings**: language (nineteen, or that of Windows), theme, accent colour, the size of the window's text, the previews'
  graphics, the image editor, and the mode: PS2 or PC port (see [Limits](#limits)).
- **A disc image opens too**: an `.iso` of the game (any region, or the A0.98 prototype) is unpacked once into a folder
  beside it, and the program works on that folder.

## Cars

The cars go by their names, in three lists: Racing, Police and Traffic. The 3D view shows the car put together as the
game draws it. **Restore the whole car** puts back everything of one car and leaves the others.

### Skins

- Click a skin's number to see it on the car.
- **Edit in an image editor** opens the skin in your own program (Photoshop, GIMP, Paint...). Every save there comes back
  to the car by itself.
- **Take from a file...** takes any picture, scaled to the skin's size; the small skin of the far bodies is painted too.
  **Save as PNG...** gives you the file.
- **All pictures of this car...**: its lights, badges, icons and the rest.

### Colours

- **Colour**: any skin of any car in another paint. Take one of the 13 colours the police radio can name, or any other from
  the palette or by its number (#RRGGBB). The seams go with the paint; badges, lamps, glass and grilles stay, and so do
  the seats, unless the car has them in the paint's colour in the game too. A car of several colours (stripes, a police
  car's doors) has each of them to change alone. The far body's small skin and the square in the car select follow by
  themselves. **Original colour** puts the disc's back.
- **Police radio**: a car in one of the 13 colours is called by it. A colour of your own is not named: the police say the
  car alone, from the game's own recordings. The one phrase that has no car in it, only "a red sports car", is left out then;
  the HSV Coupe GTS and the Ferrari 360 Spider NFS Edition have no other, as the game never names them.
- **Shine**: gloss, metallic or pearl. Auto takes what the game's own nearest colours have.
- **+** adds a colour to a racing car or an NFS Edition, up to 10 each: first the 13 colours of the police radio are
  offered, or a copy of the skin in view. You choose it in the car select, and the rivals drive in it too, on the PS2
  and in the PC port; a PS2 game for two shows the first 8. **Delete this colour** takes it away again. Police and
  traffic cars take no more colours, theirs can be repainted.
- **NFS Edition (PC)**: the BMW M5 and the BMW Z8 have an NFS Edition in the PC port (from 0.20, Options > Extras > Extra Cars &
  Liveries). When the game's folder has the port's `speed.exe`, their skins stand after the car's own ones: look at them in
  3D, repaint them, edit them in an image editor, take the original back. A changed one is a PNG in `data\replace`; more
  colours cannot be added to them. A car put in the place of the M5 or the Z8 is its NFS Edition too.
- **Extra (PC)**: the colours the PC port adds to ten of the game's cars by the same option (the BMW M5, the Viper GTS, the
  Corvette Z06, the F1 LM, the 911 Turbo, the XKR, the Diablo, the Murcielago, the Speedster and the VX220) are shown and
  changed the same way.
- **Not in the game**: five skins lie in the game's files that no car shows (the BMW M5 and Z8, the 360 Spider and Challenge, the
  Jaguar XKR). **Copy to the car's colours** under such a skin, and under one of the port's, makes it a colour of the car: for
  the car select, for the rivals, on the PS2 too.

### Model

- **Save as OBJ...** writes an OBJ and MTL:
  - every part as its own object: the four levels of detail of the body, tyres, brakes, mirrors, wipers, plate, wheel
    blur and scuffs;
  - the whole car put together, for looking at;
  - the pictures, if you want them: mesh only, the default skin, some skins, or all of them.
- **Replace the model...** takes the OBJ back, in any shape: any number of polygons and any topology, made in Blender or
  anything else.
  - **Now** and **Original** compare the two, before anything is saved.
  - Parts that the OBJ does not have stay as they were, byte for byte. Names that Blender numbered (`.001`) find their
    parts, and a model in centimetres is brought back to metres.
  - When only the near body took a new shape, the program offers to make the far ones (B, C, D) of it, each with about as
    many triangles as it had.
  - What came out otherwise than the OBJ has it (a part or a material the game does not know, a body without picture
    coordinates) is said, and you choose whether to keep it.
  - The volume other cars hit follows the new body. The damage dents keep working.
- The view shows each level of detail with any skin. The two far levels (C and D) show the small skin and only the parts
  the game draws there. With Settings > Graphics **Advanced**, the car is drawn as the car select screen draws it.
  **Hood camera**, in the view's own window, is the Windows port's hood camera on that car.
- Skins, headlights and brake lights (off, on and broken), windows, tyres and the underside keep working as the game's
  own slots.

### Physics

- The main numbers in plain units: weight, engine power and tyre grip (times the original), speed limiter, brakes,
  steering, gears, final drive, drag, each beside its original, and the engine's torque on a graph.
- **Show every number** opens the whole record: wheels, tyres, body, suspension, gearbox, engine, aerodynamics, control.
- The **HP version** (the car's faster twin) has its own numbers.
- **Compare with** another car: its numbers beside, and both torque curves on one graph.
- The numbers can be saved to a file and taken into another car. A number the game cannot use (no weight, a gear of 0)
  is refused with the reason. The inertia follows a new weight or size by itself.

### Sound

The engine's sounds (12 loops and the horn): hear them, save them as WAV, replace them. The page says which other cars use
the same set.

### In menus

The full and short name, 0-60, top speed and power that the car select screen shows, in every language. These are only
words; the physics is the car.

## From Underground

Experimental. An earlier form of this import has been checked in the game; the parts new since 0.16 (the engine sound,
the physics, the plate, the car select colours and icon) not yet.

A car of the PC game Need for Speed: Underground in place of an HP2 car (the game has exactly 64 car types and no free
one). Underground's cars are on a strip; one view switches between the Underground car, the car it replaces and the
result. Only that car changes: other cars' edits stay.

- **Body**: the car's stock body at each level of detail, with its collision volume fitted to the new body.
- **Skins**: Underground's first nine gloss paints, each made as Underground makes it: the paint with its panel lines,
  grilles, trim and badges. Every part takes the colour of its Underground material (black plastic, chrome, the frames
  round the windows).
- **Wheels and brakes**: its stock wheels (rim and tyre) and brakes, where Underground puts them; the physics follows.
- **Lamps**: they switch on, off and break as HP2's do, with their flares, lamp glass and the centre brake light.
- **Glass**: the windows are glass, with the windscreen and the rear window in their own slots.
- **Plate**: Underground's licence plate, in its place.
- **In menus**: its name, badge and figures, the colour swatches of its skins and the icon on the car strip.
- **Physics** (optional): its tyres, weight, suspension, gearbox, drive and engine, the engine's pull scaled to the
  replaced car's per tonne; steering, brakes, downforce and top speed stay the replaced car's.
- **Engine sound** (optional): Underground's engine loops made into an HP2 engine bank. On the Windows port the pitch
  follows Underground's own; a PS2 plays it close to it.
- With Settings > Graphics **Advanced**, the Underground car is drawn as Underground's garage draws it.

## Tracks

The tracks go by their names, each with a map of its routes. Its models and its pictures are on two tabs.

- **Open in 3D**: the whole track with every object in place (about half a million triangles), drawn the way the game
  draws it, in four views at once. Each view is one of:
  - **Top**: a map from above;
  - **Free**: fly over the track with W A S D and Q E (Shift goes faster);
  - **Driver**: the view from a car on the starting grid, at any of its eight places, in either direction. **Drive on
    collision** drives on the track's own collision surface: up kerbs and slopes, under bridges, stopped by walls and
    rails.
- Each view shows any of these layers:
  - **Scene**: the track as the game draws it, with the objects of the chosen direction (forward or backward);
  - **Collision**: the surface the cars drive on, coloured by terrain (road, verge, grass, walls...);
  - **Lanes**: the AI's racing routes, the road edges it keeps to, its driving lines and the traffic lanes;
  - **Marks**: the starting grids, start lines, split points and the replay cameras with their paths.
- Click a spot to see its collision polygon: terrain, flags, slope and height. **Measure** lays a ruler of any number
  of points: length, length on the map and height change.
- **Export OBJ** in the viewer writes the collision, the lanes and the camera paths, in the same space as the track's
  models.
- **Save as OBJ...** writes the track's models, with the whole track put together in a second file for looking at.
  **Replace parts...** changes the models that are in an OBJ: the road, the ground, buildings, trees and signs. A model
  that is placed several times changes everywhere it stands. The game's visibility culling grows to take in the new
  shapes.
- **Pictures**: the track's own, edited as the [Pictures](#pictures) page does it.

## People & things

The models that are neither a car nor a track:

- the menus': the car's platform, the car cover, the track select's small tracks;
- the race's: the spike belt, the smoke bomb, the rocket, the roadblock barrel, the shaking bushes, the ticket book, the
  markers, the drivers and the cops at three levels of detail;
- the cut-scenes' drivers and cops;
- the dashboards of the Barchetta, the F50 and the Spider in the cockpit view (panel, wheel, needles).

**Look in 3D**, **Save as OBJ...** with their pictures, and **Replace from an OBJ...**: any shape. The people keep the
bones they move by.

## Texts

- Every text of the game in English, French, German, Italian, Spanish and Swedish. Double-click a line to change it.
- **Save as a table...** and **Take a table...** (tab-separated UTF-8) for Excel, LibreOffice or a translation tool.
- A text with letters the game's font has not, one that lost a value the game puts in (`%s`), or one longer than its
  place is refused with the reason; the others of the table go in.
- **Show the port's texts** shows the Windows port's own translations and additions next to the game's.

## Menu screens

- Every screen of the menus and the HUD, drawn as the game draws it, with the game's own fonts and pictures.
- Drag an object on the preview, or change its fields: position, scale, layer, visible or not, colour and transparency,
  text, and picture. A colour is chosen in a palette and is seen on the screen while it is being chosen.
- The HUD is drawn with the minimap, whose place and size are in the game's code and not in its files: 3D, 2D or the whole
  track, at its own place or at the bottom, where the PC port can have it. It cannot be moved here; it is there to
  place the rest of the HUD around it.
- **Minimap colours:** the road and the dark ground, on every track at once, on the PS2 too; and in the PC port (0.21 and
  later) the marks: you, the rivals, the police, the roadblocks, the start, the ghost, the second player, and the two of Be The
  Cop. The map shows one mark of each kind, and one button brings the game's own colours back.
- **As the port draws them** shows the menus with the Windows port's own pages and rows (Graphics, Controls, Profiles
  and others), to look at. **Take them from the port...** starts the game for a few seconds to read them.

## Pictures

- Every picture of a file goes out as PNG and comes back by name: the menus, the HUD, the shared car pictures (windows,
  tyres, plates, brakes), and on the cars' and tracks' own pages theirs.
- **Tiles** or **List**, and a zoom window with sharp pixels, the see-through parts on a chequerboard, and the disc's
  picture beside the new one.
- **Edit in an image editor**: as with the skins, every save there comes back by itself.
- A picture of the same size keeps its format (4 or 8 bits with a palette, or 32 bits).
- A PNG of another size gives the picture that size, after a question. A 16-colour picture can become 256-colour on the
  way.
- **PC port mode**: a larger PNG for a picture of the menus or the HUD goes into `data\replace` as `<name>.png`, at a
  whole number of times the game's size. The game's own file stays, and the port draws yours in its place: the same size on
  the screen, sharper. **Restore original** takes it out. In PS2 mode such a picture comes out larger on the screen.
- A PNG without transparency keeps the old picture's, and the program says so.
- One texture may take as much of the game's texture memory as the largest on the disc: 1024 x 1024 at 16 colours,
  1024 x 512 at 256. A bigger one is refused, and 256 colours that would not fit stay 16.
- Textures that show the same pixels under other names keep their colours. These are an HP version's or a dash in
  other colours.

## Music

The 23 tunes of the EA TRAX Jukebox, and as many more as you add.

- **Add music...** takes WAV, MP3, OGG, FLAC and AIFF files, several at once or dropped on the window, as new tracks at
  the end. A file whose tags give a title and a genre goes in with nothing asked: artist, title, album and genre come
  from the tags. Only a file without them asks for its fields.
- **Name and where it plays...** changes a track's artist, title, album, genre and where it plays by default: Off, World
  Racing, Hot Pursuit, Menu, Menu/Racing or Always.
- **Remove from the jukebox** and moving up and down change the list. **Replace with a file...** puts a music file in
  place of a track's sound. A tune can be any length.
- The game itself has room for 6 genres, 20 tracks a genre and 32 tracks in all. The Windows port after 0.17 lifts
  those limits.

## Sounds

- **Effects**: 26 banks, among them the menu, the race, the regions and an engine bank for each car.
- **Speech**: the commentary and the police radio, in each language, every bank by its name (`19AddPrime`, `CarDa`...).
  A clip can be any length: the game plays each clip to where the next one starts, so the speech file is laid out
  anew round the clips you put in, with no pause after a shorter clip and nothing cut from a longer one.
- **BAN & DAT Rewrite**: one button for a whole voice-over. Pick a folder of speech WAVs (or a tree with
  `Speech\<LANGUAGE>`): the speech is made anew from the disc's, with those WAVs in, every clip at its own length.
  Whatever earlier imports left in the files goes; a clip not in the folder is the disc's.
- Play any sound, save it as WAV, or replace it with your own WAV (any rate, 8 to 32 bits, whole numbers or float). It is
  converted to the game's format, rate and channels by itself. A replaced effect loops if the original did.
- The chosen sound's **waveform** shows under the list. Once it is replaced, the original's shows under it: play either
  one, from any point, to compare.
- **Many at once**: save a bank or a language's speech, change the WAVs you want, and take the folder: every WAV goes
  back into the sound of its name.
- **All the game's sound** as one tree of folders (`Effects\<BANK>`, `Music`, `Speech\<LANGUAGE>`): **Save every
  sound...** writes it whole, **Take every sound...** takes such a tree, or any part of it, in one go.
- WAVs left as they were saved are passed over, since every new encoding loses a little. The files that match no sound
  are named, and how much each effects bank grows.

## Movies

- **Play** a movie with its sound.
- **Save as AVI...** makes an ordinary AVI with its sound.
- **Replace with a video...** takes any video (MP4, AVI, MKV, MOV...) with its sound, or with a WAV of your choice. A wide
  one is shown whole between black bars, fills the screen with its edges cut, or is stretched, as you choose. It is set to
  30 frames a second and encoded in the game's own movie format. The length is free and the quality is adjustable.

## My changes

What waits to be saved, and every file the program changed: what it is, when, its size now and the disc's, and the mod it
came from. Open a file for its earlier versions: **Put this version back**, or **Restore original**. The file as it is now
is kept first, so this can be undone too. **Restore all originals...** puts the whole game back; **Delete the earlier
versions...** frees the space they take.

## Mods

A mod as one file (`.hp2mod`) to share: a name, an author, a version, a description and the changed files you choose.

- **Install a mod...** (or a drop on the window) puts its files into the game, after telling you which files it changes
  and whether any of them is changed already, by you or by another mod, or belongs to another region's disc.
- **Remove the mod...** puts back what it replaced. Mods can be removed in any order, and what another installed mod brings
  too stays: a newer version can go in over the older one, and the older one out after that.
- Mods that add new files to the game go together: the game's list of files has those of each.
- Two mods may change the same file, and a mod goes over your own changes: what each changed goes in. Skins of different
  cars in `CARS\TEXTURES.tex`, numbers of different cars, added colours and a mod's own new pictures in `GLOBALB.BUN`,
  texts and models in one file all stay. Where both changed the same thing the later one's is taken, and the log names it. A file that cannot be
  put together this way goes in whole.
- A damaged file is refused and changes nothing.

## Disc image

A disc image of the game with every change you saved, for PCSX2, OPL or a disc for a PS2. A modded image has been
checked in PCSX2.

- It needs the original image the game was installed from, which is only read. The game's archive is made again from
  the installed game.
- Everything else is the original's, byte for byte: the boot files, the PS2 logo and the system modules. Both of the
  disc's file systems follow the archive's new size.
- The image is read back and checked when it is made.
- The port's own translations, menu pages, settings and `data\replace` pictures stay in the port. Pictures over 1024 a side, which a PS2
  cannot draw, are named before the image is made.
- Textures given a new size are not recommended on a disc yet: they are named too.

## All files

In Settings: every file of the installed game with what it is and its status:

- **used** (the game names it, or it was read in play);
- **unused**;
- **not seen**;
- **empty**;
- **the port's own**;
- **a backup**.

## Limits

- New textures cannot be added. A bigger texture makes its file bigger, so keep car textures to what you need.
- A car part holds at most 32,767 strip vertices (a body of about 20,000 triangles).
- From further away the game draws a car's simpler bodies (B, C, D). An OBJ with a new body A only leaves the old ones
  there; the program says so and offers to make them of the new one.
- On a PS2 a race leaves about 5 MB free for all the cars together, and a track takes up to about 16 MB with its textures.
  The Windows port gives the game 128 MB from version 0.20 on.
- Tracks keep their collision, the AI's routes and the cameras, so cars drive on the old ground. A car's wheel positions
  are in its Physics.
- The sound chip has 2 MB for every sound bank loaded at once, and a race leaves little of it free, so keep new
  effects short.

**Settings > Mode**. After a save the program warns about what passes the room there is, **Check now** looks at everything
at once, and a bar at the bottom of the page shows how full each room is for that page: the fill, a yellow line at the
margin and a red line at the limit. The mouse over a row lists what fills it.

- **PS2** (the default): pictures up to 1024 a side, the sound memory, the Jukebox's 6 genres, 20 a genre and 32 tracks, the
  cars' memory in a race.
- **PC port**: 128 MB for the whole game (port 0.20 and later; the game itself takes about 24 of them), pictures up to 2048
  a side, no limits of the Jukebox. The port keeps the PS2's sound memory and the game's texture memory, so what passes
  those is refused either way.
