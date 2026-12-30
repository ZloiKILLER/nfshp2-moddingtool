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
| `car.rs`, `physics.rs`, `stats.rs`, `numbers.rs` | the car type records and the figures of the menus |
| `text.rs`, `screens.rs`, `things.rs`, `track.rs`, `names.rs` | texts, menu screens, other models, tracks, everybody's names |
| `sound.rs`, `audio.rs`, `movie.rs`, `codec.rs`, `dll.rs` | sounds and the Jukebox, music files, movies, the libraries they need |
| `donor.rs`, `convert/`, `u1engine.rs`, `u1look.rs` | Underground's cars, made into the game's |

| In `crates/modtool/src` | What it is |
|---|---|
| `app.rs`, `frame.rs`, `pages/` | the program's state and jobs, the window's frame, a file for each page |
| `view.rs`, `carview.rs`, `trackview.rs` | the 3D views |
| `rooms.rs` | the mode (PS2 or PC port), its warnings and the bars |
| `lang.rs`, `ru.rs`, `ru_new.rs`, `help_*.txt` | the window's language: the English text is the key |
| `script.rs` | the window driven by a script, for the checks (feature `check`) |

## Two changes of one file

A mod package holds whole files and, for each, the sum of the original it was made over. When the file in the game is
changed already and its original is the same one, the three are put together (`merge.rs`): language files text by text;
other files chunk by chunk when both have the same chunks, texture packs picture by picture, leaves of one size word by
word. A file that cannot be taken apart this way goes in whole, as before. Removing a mod takes its changes out from under
the later ones by the same rule. The package format is that of the Python 0.17: both programs read each other's mods.

## Sharper pictures of the port

The menus and the HUD draw a picture as large as it is in the game's file, so a larger one there comes out larger. The
port looks for `data\replace\<name>.png` first (small letters; everything but letters, digits, `.`, `_` and `-` as `_`)
and draws it in the place of the game's when it is a whole number of times as large. In the PC port mode the Pictures page
writes there, for `FRONTB`, `GLOBALB`, `INGAMEB`, `TSELECT`, `DYNTEX` and `HUDTEX`.

## Checks

```sh
sh tools/test.sh      # every test, side by side
```

The tests compare with what the Python program made of the same files. The hashes and samples taken from the game's own files
are not in this repository, so the tests that need them are skipped here; the rest work on files made up for them
(`golden/`). `tools/untranslated.py` lists the window's texts that have no Russian yet. The feature `check` builds the window
driven by a script (`crates/modtool/src/script.rs`).
