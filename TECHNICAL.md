# Technical notes

## Building

You need:

- Windows 10 or 11, 64-bit;
- [Rust](https://rustup.rs) (the release is built with 1.101), the `x86_64-pc-windows-msvc` toolchain, with Visual Studio's
  C++ build tools: they compile the codec library `crates/hp2/codec/hp2codec.c` too.

Then:

```sh
cargo build --release -p modtool      # target/release/ModTool.exe
```

`sh tools/release.sh` (from Git Bash, with Python) builds the exe of a release: the same, without the names of your folders
in it. The exe carries everything it needs: the codec library is compiled in, libsndfile and FFmpeg lie packed in
`crates/hp2/lib/` (see [LICENSES.md](LICENSES.md)).

## The command line

`ModTool.exe [GAME]` opens the window; `ModTool.exe --help` lists what it does without one: cars, pictures and sounds out
and in, disc images, `restore`, and `verify`, which reads every car of an install and checks that the file written back is
the disc's byte for byte and that a model exported and imported again is the same.

## How it is put together

- `crates/hp2`: the library. The file formats, the changes, mods; no window.
- `crates/modtool`: the window (egui over OpenGL, the 3D views in the same context) and the command line.
- `crates/hp2/codec/hp2codec.c`: the movie codec, the PS2 sound codec and JDLZ.

| In `crates/hp2/src` | What it is |
|---|---|
| `stage.rs`, `edits.rs` | the changes not saved yet, laid over the game's files, and each kind of change the pages make |
| `history.rs`, `merge.rs` | `.orig` files, earlier versions, mod packages; two changes of one file put together |
| `limits.rs` | the room there is on a PS2 and in the PC port |
| `disc.rs`, `iso.rs`, `files.rs` | the disc's archive, disc images, the survey of every file |
| `chunk.rs`, `geometry.rs`, `strip.rs`, `obj.rs` | bChunk containers, models, their strips, Wavefront OBJ |
| `simple.rs` | a body with fewer triangles, for the far views |
| `assets.rs`, `restore.rs`, `scene.rs`, `look.rs`, `collide.rs` | cars out and in, put back, put together, drawn, their collision volume |
| `tex.rs`, `quant.rs`, `pic.rs`, `sharp.rs` | texture packs, palettes, pictures, the port's sharper ones |
| `paint.rs`, `colour.rs` | a skin's paint made another; the colours a car can be chosen in, and more of them |
| `extra.rs` | the cars that the PC port adds, read from its `speed.exe` |
| `car.rs`, `physics.rs`, `stats.rs`, `numbers.rs` | the car type records and the figures of the menus |
| `text.rs`, `screens.rs`, `things.rs`, `track.rs`, `names.rs` | texts, menu screens, other models, tracks, everybody's names |
| `sound.rs`, `audio.rs`, `movie.rs`, `codec.rs`, `dll.rs` | sounds and the Jukebox, music files, movies, the libraries they need |
| `donor.rs`, `convert/`, `u1engine.rs`, `u1look.rs` | Underground's cars, made into the game's |

| In `crates/modtool/src` | What it is |
|---|---|
| `app.rs`, `frame.rs`, `pages/` | the program's state and jobs, the window's frame, a file for each page |
| `view.rs`, `carview.rs`, `trackview.rs` | the 3D views |
| `rooms.rs` | the mode (PS2 or PC port), its warnings and the bars |
| `lang.rs`, `../lang/` | the window's language: `<code>.txt` has a line for each text (the English one, a tab, the translation), `<code>.help.txt` is the help |
| `script.rs` | the window driven by a script, for the checks (feature `check`) |

## Two changes of one file

A mod package holds whole files and, for each, the sum of the original it was made over. When the file in the game is
changed already and its original is the same one, the three are put together (`merge.rs`): language files text by text;
other files chunk by chunk when both have the same chunks, texture packs picture by picture, leaves of one size word by
word. Texture packs that only some of the three have at their ends (a mod's own pictures) are set aside by their names first
and laid at the end again, at the same place in a line of 128 bytes. A file that cannot be taken apart this way goes in whole,
as before. When a mod under others is removed, the later ones go in again one after another over what stood before it, so
what two mods both bring stays until the last of them is out. For that a file that was put together keeps the package's
own copy in `modsuite\mods\<id>\own`, and one that went in as it is has `"whole": true` in `mods.json`. `data\index.txt` is
joined and parted by its lines: it names the files every installed mod added and no others, as the game does not start when
a file it names is not there. The package format is that of the Python 0.17: both programs read each other's mods.

## Sharper pictures of the port

The menus and the HUD draw a picture as large as it is in the game's file, so a larger one there comes out larger. The
port looks for `data\replace\<name>.png` first (small letters; everything but letters, digits, `.`, `_` and `-` as `_`)
and draws it in the place of the game's when it is a whole number of times as large. In the PC port mode the Pictures page
writes there, for `FRONTB`, `GLOBALB`, `INGAMEB`, `TSELECT`, `DYNTEX` and `HUDTEX`.

## A car's colours

A colour is a whole picture of 512x320 in 16 colours, so the paint is found by where the model's strips under the paint's light
lie on it (`paint.rs`). A car type's record lists the numbers of its colours, ten at most; `SkinInfo` in `GLOBALB.BUN` has
for each the name of the paint, its light, its square and what the police call it (`PaintType`, one bit a colour). A colour that is
not one of the 13 they have a word for gets 8192, "any colour", which the game itself gives its police cars and traffic: the
speech banks hold every car's name without a colour under it.

The game reads only the first 128 KB of the table of `CARS\TEXTURES.tex`, which leaves room for 15 pictures more. So the
pictures of the added colours are in a texture pack of the tool's own at the end of `GLOBALB.BUN`, which the game keeps in
memory whole: about 85 KB for each colour. When the last of them is deleted the file is the disc's again, to the byte.

The PC port's own cars (the NFS Editions of the BMW M5 and Z8) and the colours it adds to ten of the disc's are in none of
the game's files. Their paints and pictures are a resource of the port's `speed.exe`, `ALPHA_CARS`, which `extra.rs` reads; an
NFS Edition has the model of the disc's car, and its physics but for more torque at high revs. A copy of one of these colours in the
game's own files keeps its name, its light and its word.
The port draws `data\replace\<name>.png` in the place of a picture of that name, so a changed skin of theirs is two such files,
`bmwm5_skin61.png` and the small `bmwm5_skin61b.png`, and the program itself is never written.

## The minimap

No screen of the game has it as an object: `TrackMap` in the game's code draws it over the race's HUD, with the places and
sizes in the code. `hudmap.rs` has the same numbers and draws it the same way from the game's pictures (`TRACK<n>_MAP`,
`MAPBACK`, `TRACKMAPFRAME`, `CAR_MARKER`, `START_LINE`, `BKGBMP`), over the layers 24 to 20 and 15 and under the others.

Its colours are in two places (`mapcolour.rs`):

- The road is `TRACK<n>_MAP` in each `TRACKS/TEX<n>TRACK.tex`, white on a grey palette, and the ground is `MAPBACK` in
  `GLOBAL/INGAMEB.BUN`. Only their palettes are written, always from the disc's, so no pixel changes and white gives the disc's
  bytes back. A picture of one's own is painted by its lightest colour, and a sharper one in `data\replace` along with it.
- The marks' colours are a table in the game's code, `TrackMapMarkerInfo`. The PC port (0.21 and later) reads others from
  `data\replace\minimap.ini`, a line a mark, `rival = #FF6A00`, as the colour is seen: `player1`, `player2`, `cop_player`,
  `rival`, `cop`, `ghost`, `start`, `pursued`, `roadblock`. A mark that is not there keeps the game's colour.

## Checks

```sh
sh tools/test.sh      # every test, side by side
```

The tests compare with what the Python program made of the same files. The hashes and samples taken from the game's own files
are not in this repository, so the tests that need them are skipped here; the rest work on files made up for them
(`golden/`). `tools/untranslated.py` lists the window's texts that have no Russian yet, and how the other languages differ
from it. The feature `check` builds the window driven by a script (`crates/modtool/src/script.rs`).
