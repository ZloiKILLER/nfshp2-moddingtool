# NFSHP2 Mod Tool

A Windows program for modding **Need for Speed: Hot Pursuit 2** (the Blackbox PS2 version, on a PS2 or in the
[Windows port](https://github.com/ZloiKILLER/nfshp2-port-win)). It takes the game's assets out of an installed game or a
disc image, shows them, and puts your changes back:

- cars, each on one page: skins and colours, model, physics, engine sound, its name and figures in the menus;
- cars of Need for Speed: Underground in place of the game's;
- tracks: models and pictures, with a viewer of four views (scene, collision, AI lanes, grids and cameras);
- other models: the menus' and the race's, drivers, dashboards;
- texts in all six languages, menu screens and pictures;
- sound effects, music (the Jukebox: add, remove, reorder) and speech;
- movies, with a player;
- mods: your changes as one file to share, and other people's installed and removed;
- a PS2 disc image with your changes.

Made by ZloiKILLER, based first of all on [NFSHP2-ModSuite](https://github.com/TechX1320/NFSHP2-ModSuite) by
TechX1320. The full list of what can be changed is in [FEATURES.md](FEATURES.md). Building it and how it works inside are
in [TECHNICAL.md](TECHNICAL.md), whose work it stands on and the libraries it carries in [LICENSES.md](LICENSES.md).

Version 0.17 is the program written anew in Rust. It does everything the Python program did, on the same files: mods,
originals and earlier versions made by the older one (`ModManager.exe`, up to 0.16) stay good, and that one can be deleted.
Its sources are in this repository's history.

**No game data is included.** The program works only on a game you have installed yourself from your own disc.

## What you need

- Windows 10 or 11, 64-bit, and a video card with OpenGL 3.3.
- Hot Pursuit 2 installed by the [Windows port](https://github.com/ZloiKILLER/nfshp2-port-win) from your own disc, or a
  disc image (`.iso`) of your own disc, which the program unpacks into a folder beside it.
- For the Underground car import only: your own install of the PC game **Need for Speed: Underground**.

## Starting it

1. Download `ModTool.exe` from [Releases](https://github.com/ZloiKILLER/nfshp2-moddingtool/releases).
2. Start it. It is the whole program in one file, with nothing to install.
3. It finds the game where the port installed it. If it cannot, click **Change...** at the bottom of the side menu and
   choose the folder that holds the game's `speed.exe`. **Open a disc image (.iso)...** on the first page opens an image.

The first page asks what you would like to change and takes you there. The side menu on the left has the sections, and a
section's pages are the tabs at the top. **Ctrl+K** finds anything by name, and files dropped on the window go where they
belong.

What you change, on any page, waits in the bar at the bottom of the window. **Save to game** writes all of it at once;
**Discard changes** drops it.

**Settings** (the gear):

- **Language**: that of Windows, or one of nineteen: English, Čeština, Deutsch, Español, Français, Hrvatski, Italiano, Magyar,
  Nederlands, Polski, Português, Română, Svenska, Türkçe, Ελληνικά, Русский, Српски, Українська, Қазақша. A wrong word in yours?
  Tell it in Issues: a language is one plain text file (`crates/modtool/lang`);
- the theme, the accent colour and the size of the window's text;
- **Mode**: what your mod is for.
  - **PS2**: the program warns when your files pass what a PS2 has room for.
  - **PC port**: the game has 128 MB of memory (port 0.20 and later), pictures go up to 2048 a side, the Jukebox takes any
    number of tracks, and larger pictures of the menus and the HUD come out sharper, not larger;
- **Graphics**: the previews in a simple light, or as the game draws them;
- **Image editor**: the program that opens when you edit a skin or a picture; every save in it comes back by itself.

## Your files are safe

- The first time a file is changed, the disc's version is kept beside it as `<file>.orig`. **Restore original** puts
  that version back.
- Every later write keeps the version it replaces too (the last 5 of each file, in `modsuite\history` beside `data\`).
  The **My changes** page lists every changed file with its versions, and puts any of them back.
- A save writes every file or none. A failed one says why, leaves the game as it was and keeps your changes waiting.

To be safe, try bigger changes on a copy of the game's folder first. **The game must be closed** while you save into it.
