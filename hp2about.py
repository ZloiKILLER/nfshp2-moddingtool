"""The window's head, Help and About, as the port's Saves Manager (nfshp2-port-win, recomp/savestransfer) has them: the game's name and
what the program is for, and on the right Help and About with Windows' own icons for them (imageres.dll, the stock Help
and Info icons). Help is a window of its own over the main one; About is Windows' task dialog."""

import os
import sys
import tkinter as tk
from tkinter import messagebox, ttk
from hp2i18n import tr

NAME = "NFSHP2 Modding suite"
VERSION = "0.16"                  # the program's own (the exe's file properties), not the game's
AUTHOR = "ZloiKILLER"
YEAR = "2026"
TITLE = "NFS Hot Pursuit 2"
SUBTITLE = "Modding suite: cars, tracks, models, textures, texts, menus, sound and movies"

HERE = os.path.dirname(os.path.abspath(__file__))
BASE = getattr(sys, "_MEIPASS", HERE)

HELP_TEXT = """\
The NFSHP2 Modding suite opens the cars, tracks, models, textures, texts, menus, sound and movies of the installed PC \
port, shows them, and saves your changes back into the game. It works on the unpacked files in the port's data\\ \
folder, not on a disc image.

The first time a file is changed, the original is kept next to it as <file>.orig, and Restore original brings it \
back. Every later save also keeps the version it replaces (the newest 5 per file, in modsuite\\history next to \
data\\), so any save can be undone on the Changes page. A changed file is written in full and then swapped in, so a \
failed save never leaves a half-written file.

THE GAME FOLDER
The game folder is found automatically where the port's setup installed it. If not, click Change… at the bottom of \
the sidebar and select the folder that contains speed.exe. Reload reads the game again.

THE WINDOW
The sidebar on the left has the sections: Cars, Tracks, Models, Texts & menus, Sound & movies, Tools and Changes & \
mods. The tabs under the title are the section's pages; a section opens on the page you used last. Ctrl+PgUp and \
Ctrl+PgDn go through every page. The button at the top of the sidebar (or Ctrl+B) collapses it to a strip of icons \
and expands it again. The number on the Changes & mods icon counts the unsaved changes. The title shows where you \
are; on pages with a list, Filter (Ctrl+F) narrows it. The line at the bottom shows the last message: green when \
ready, amber while working, red for an error. Log opens the full log.
    Search (Ctrl+K): type part of a name to go to a page, a car, a track, a texture or texture file, a sound source, \
a model, a menu file or a movie, or to run a command. Arrow keys select, Enter opens, Esc closes.
    Drag and drop files onto the window to import them: a mod package (.hp2mod) installs; an OBJ goes to the car \
shown (Cars, Garage) or to the selected track or model (Tracks, Models); PNGs (or a folder of them) go to the \
texture file shown, or to the car's textures in Garage; WAVs (or a folder) go to the sound source shown; a video \
replaces the selected movie; a JSON goes to Car physics and a TSV to Texts. You get the same questions as with the \
page's own buttons.
    Settings (the gear at the bottom of the sidebar): theme, accent colour and UI scale (100 to 175%, after a \
restart; Restart now does it at once), Graphics for the previews (Basic: simple lighting; Advanced: as the \
game draws them, its lighting, materials, car paints and the car select screen's reflections) and Limits PS2.

EVERY PAGE
The lists mark with ● what differs from the original. The column on the right holds the page's actions: the accent \
button is the one that puts your work into the game (Import, Replace, or Save to game on pages that collect edits \
first), Discard changes drops unsaved edits, and Restore original at the bottom brings back the original files.

CARS
All cars: the cars, their parts and levels of detail, with the car in 3D.
    The view: left-drag rotates the car, right-drag or the wheel zooms, middle-drag pans. Detail A to D, Wireframe, \
and Open in window for a bigger view. Click a skin on the right to see it on the car.
    Export OBJ saves every part (the file to edit and import back), the assembled car and its textures: mesh only, \
the default skin, some skins or all of them.
    Import OBJ accepts any shape. The viewer shows the car before and after, and Save to game applies it.
In Blender: import and export with Up Z, Forward Y, and keep the object and material names.

GARAGE
One car with everything the game keeps for it. The strip at the top selects the car (the same car as on All cars); \
the view shows it with its name and the menu figures; the tabs on the right hold its model, its textures, its \
physics (and its HP version's), its car select texts and its engine sound bank.
    Physics and Stats: change a value and press Enter (or leave the field). Highlighted values are not saved yet; \
Save to game saves the physics and the texts together, and Discard changes drops this car's unsaved edits.
    Model and Textures import the same way as All cars and Textures: an OBJ, or PNGs named after the textures.

TEXTURES
Every texture of a file, exported as PNG and imported back by name. List or Tiles shows them as rows or as pictures.
    Zoom (click the preview, or double-click in the list) opens the texture large. The wheel zooms (whole steps keep \
the pixels sharp), dragging pans, and A toggles transparency. When the file was changed, Current, Original and \
Side by side compare it with the original (Space switches), shown at the same size.
    A PNG of the texture's size keeps its format.
    A PNG of a different size resizes the texture, and a 16-colour texture can become 256-colour. The file grows by \
the new pixels. The game keeps the PS2's memory limits, so keep car textures only as large as you need.
    One texture can use as much texture memory as the game's largest (2048 blocks): up to 1024 x 1024 at 16 \
colours, or 1024 x 512 at 256. Larger ones are refused, and 256 colours that would not fit stay at 16.
    Textures that share another texture's pixels (an HP version, a dashboard in other colours) keep their colours.

CAR PHYSICS
Every value of each car type: wheels, tyres, mass, suspension, gearbox, engine, aerodynamics, brakes, top speed. \
Double-click a value to edit it. Export all as JSON and Import JSON handle many cars at once. Compare with shows \
another car type's values next to them, with the differences highlighted. The graph under the table is the torque \
from idle to max rpm for both cars on the same axes (the original dotted when it was changed), with the red lines \
dashed.

TRACKS
Open track viewer shows the whole track as the game draws it, in four views at once (1 view enlarges the one you \
clicked last; double-clicking a view does the same and back). Each view's title says what it is and what it shows:
    Top: a map from above. Drag to pan, wheel to zoom; right-click places the driver. The driver is the amber arrow \
with its field of view; the free views are the white squares.
    Free: fly over the track. Left-drag rotates, the wheel or right-drag zooms, middle-drag pans, W A S D Q E fly \
(Shift: faster).
    Driver: the view from the driver's seat. With Drive on collision you drive on the track's own collision \
surface: W accelerates, S brakes and reverses, A D steer, Shift gives more power; walls and rails stop you, and the \
bottom line shows the ground under you. Without it, W A S D Q E move freely. Left-drag looks around.
    Scene, Collision, Lanes, Marks: what a view shows, in any combination. Collision is the surface the cars drive \
on, coloured by terrain (road, verge, grass, walls…: the legend is at the bottom), drawn see-through over the scene. \
Lanes are the AI routes: racing routes with arrows in their direction, the road edges the AI keeps to, its driving \
lines, and the traffic lanes. Marks are the starting grids (the race direction in amber), the start lines (white) \
and split points (blue) across the road, and the replay cameras (purple): the path each camera moves along, what a \
fixed one looks at, and, on a map, the stretch of road that switches to each camera. Show in the toolbar picks the \
lanes and marks, and Wireframe.
    Clicking a view (without dragging) inspects that spot: the collision polygon, its terrain, its flags (wall, \
underside, tall), its slope and its height, and highlights it. Measure: each click adds a point to a ruler drawn in \
every view; the bottom line shows the last segment, the total length, the length on the map and the height change. \
Backspace removes the last point, Esc clears.
    Export OBJ (in the viewer) saves the collision (one object per terrain, walls separate), the lanes and the \
camera paths as lines, in the same space as the track's _world.obj, for Blender and similar tools.
    Direction: Forward or Backward. The game hides some objects (barriers, signs, road pieces) in each direction, \
and so does the viewer. Grid position and Go there put the driver on that direction's starting grid (positions 1 to \
8). Overview shows the whole track again. The window remembers its views and layers.
On the page: Export OBJ saves the track's models, Import OBJ brings them back. Collision and AI routes are not \
changed: cars still drive on the old ground.

MODELS
The models that are not part of a car or a track: the dashboards of the Barchetta, F50 and Spider for the cockpit \
view; the menu platform, the car cover and the small tracks of the track select; the spike belt, smoke bomb, rocket, \
barrel, shaking bushes, ticket book, markers, drivers and cops of a race; the people of the cut-scenes. View them in \
3D, export them as OBJ with their textures, and import an OBJ back (any shape; you see the model before and after \
it is saved).

TEXTS
The game's texts in its six languages; double-click a line to edit it. Include the port's texts shows the port's \
own translations and overrides (data\\lang). Export table and Import table use tab-separated UTF-8.

MENU SCREENS
Every menu screen drawn the way the game draws it. Drag an object to move it, or change its numbers, colour, text or \
texture and click Apply. Port layout shows the menus with the port's own pages and rows (Capture port menus starts \
the game for a few seconds to read them).

MUSIC
The Jukebox's tracks (SOUND\\JUKEBOXM.JBC). Add track… adds music files (WAV, MP3, OGG, FLAC, AIFF; several at \
once, or dropped on the window) as new tracks at the end, converted to the game's sound by itself: a file whose tags \
give a title and a genre goes in with nothing asked (artist, title, album and genre from them, Cyrillic written in \
Latin letters, '-' made a space, too long a name cut, a repeated one numbered); for a file without them the track's \
fields are asked.
    Track info… (or a double-click) edits a track's artist, title, album, genre and where it plays by default: Off, \
World Racing (races without cops), Hot Pursuit (races with cops), Menu, Menu/Racing or Always; each player can change \
it on the Jukebox screen. Remove track and Move up / Move down change the list. The genres come from the tracks' genre \
names. The game itself has room for 6 genres, 20 tracks a genre and 32 tracks in all; the PC port after 0.17 has no \
such limits and keeps each profile's choices by track name. A new profile starts on the 6th track in menus, the 8th \
in races and the 15th in pursuits, so moving tracks changes those.
    Replace with file… puts a music file in place of the selected track's sound; Play, the waveforms, Export and \
Import WAV folder work as on the Sounds page.

SOUNDS
Effects and speech: play them, export them as WAV, replace them with your own WAV. The selected sound's waveform \
shows under the list; once it has been replaced (saved or not), the original's waveform shows under it, Play \
original plays it, and clicking either waveform plays from that point.
    Many at once: Export all, edit the WAVs you want, then Import WAV folder brings each back by name (Save to game \
then saves them).
    All game sound: Export all game sound saves Effects\\<BANK>, Music and Speech\\<LANGUAGE>; Import game sound \
imports such a folder, or any part of it (a sound mod), in one go, the music included.
    A WAV left exactly as it was exported is skipped, since each re-encode loses a little. The sound chip has 2 MB \
for every bank loaded at once, and a race leaves about 270 KB of it free: the import tells you how much a bank grows.

MOVIES
Play a movie, export it as an AVI with its sound, or replace it with any video (MP4, AVI, MKV…).

TOOLS
    Underground car (experimental): put a car from NFS Underground in place of an HP2 car, with its wheels, brakes, \
lights, badges and its first nine paints as skins. Its skin is made the way Underground makes it (the paint with its \
panel lines, grilles and trim), and each part takes the colour of its Underground material (black plastic, chrome, \
the frames round the windows). Its physics (with its own size only): its tyres, weight, suspension, gearbox, drive \
and engine, the engine's pull scaled to the replaced car's per tonne; steering, brakes, downforce and top speed stay \
the replaced car's. Select the Underground folder once; its cars are on the strip \
(traffic cars and part folders are left out). Click one to see it, choose the HP2 car it replaces (the game has 64 \
car slots and all are taken: BMWM5 is the safest), then Convert (about 15 seconds). The view switches between \
the Underground car, the HP2 car as the game has it and the result; Save to game writes the result, Discard drops \
it. Only that car changes: its model, its skins and lights in CARS/TEXTURES.tex and its wheels (and physics) in \
GLOBALB.BUN; other cars' edits stay. Restore original puts that HP2 car back the same way.
    Car stats: what the car select screen shows (name, 0-60, top speed, power) and the main physics values.
    Disc image: a PS2 disc image with all your changes, for PCSX2, OPL or a burned disc. Select the original image the \
game was installed from (it is only read); the game's archive is rebuilt from the installed game, and everything \
else (boot files, PS2 logo, system modules) comes from the original. The port's own translations, pages and settings \
are not included. The image is read back and checked after it is built.
    All files: every file of the install, what it is, and whether the game uses it (Scan files).

CHANGES
Every file the program changed: what it is, when, its size now and the original's, and the mod it came from. Expand \
a row for its earlier versions: Restore this version, or Restore original (the current file is kept first, so this \
can be undone too). Unsaved changes lists the edits waiting on other pages: Open page, Save, or Save all. Clear \
history frees the space the old versions take.

MOD PACKAGES
A mod as one file (.hp2mod) to share: a name, an author, a version, a description and the changed files you include. \
Install package (or drop it onto the window) puts its files into the game, and first tells you which files it \
changes and whether any of them is already changed (by you or another mod). Uninstall package restores what it \
replaced.

LIMITS
Textures up to 1024 x 1024 at 16 colours, or 1024 x 512 at 256. A race leaves about 5 MB of the game's memory free \
for all the cars together. Collision and physics do not follow a new shape: change them in Car physics.
Settings > Limits PS2: On (the default) warns after a job when the game's files pass the PS2's room: pictures over \
1024 a side, sound memory, the jukebox's 6 genres / 20 a genre / 32 tracks, the cars' memory in a race; Check now \
looks at everything. Off is for the PC port, which draws pictures up to 2048 a side and lifts the jukebox's counts: no \
such warnings. The port keeps the sound memory and the game's texture memory, so what passes those is refused \
either way. With it on, a strip over the status line shows how full the PS2's rooms are for the page in view (sound \
memory, the cars' memory, the largest picture, the jukebox), a yellow line at the margin and a red one at the room; \
it counts again by itself when a game file changes. The mouse over a row lists what fills it.

FROM THE COMMAND LINE
    ModManager.exe [game folder]          the window
    ModManager.exe --selftest GAME OUT     checks every part, writes nothing to the game
    python hp2assets.py --help             the same work without the window (in the program's folder)
"""
def _icon(name, size=16):
    try:
        return tk.PhotoImage(file=os.path.join(BASE, "icons", "%s_%d.png" % (name, size)))
    except tk.TclError:
        return None


def header(app, parent):
    """The head of the window: the game's name and what this is, Help and About on the right."""
    f = ttk.Frame(parent, padding=(10, 8, 10, 2))
    f.pack(fill="x")
    texts = ttk.Frame(f)
    texts.pack(side="left")
    ttk.Label(texts, text=TITLE, font=("Segoe UI Semibold", 16)).pack(anchor="w")
    ttk.Label(texts, text=SUBTITLE, font=("Segoe UI", 11), foreground="#555").pack(anchor="w")
    app._help_icon, app._about_icon = _icon("help"), _icon("about")
    ttk.Button(f, text=" About", image=app._about_icon, compound="left", width=8,
               command=lambda: show_about(app)).pack(side="right")
    ttk.Button(f, text=" Help", image=app._help_icon, compound="left", width=8,
               command=lambda: show_help(app)).pack(side="right", padx=(0, 6))
    if getattr(app, "theme", None) is not None:
        # the theme: System (Windows' own setting), Light, Dark, in turn
        app.theme_text = tk.StringVar(value=app.theme.label())
        ttk.Button(f, textvariable=app.theme_text, width=10, command=app.toggle_theme).pack(side="right",
                                                                                           padx=(0, 6))
    return f


def show_help(app):
    """Help over the main window, which waits for it."""
    w = tk.Toplevel(app)
    w.title(tr("Help - %s") % NAME)
    w.transient(app)
    w.resizable(False, False)
    try:
        w.iconbitmap(os.path.join(BASE, "modmanager.ico"))
    except tk.TclError:
        pass
    head = ttk.Frame(w, padding=(16, 14, 16, 6))
    head.pack(fill="x")
    try:
        from PIL import Image, ImageTk
        img = Image.open(os.path.join(BASE, "modmanager.ico"))
        img.size = (48, 48)
        w._img = ImageTk.PhotoImage(img.convert("RGBA").resize((48, 48)))
        ttk.Label(head, image=w._img).pack(side="left", padx=(0, 12))
    except Exception:       # the head without its picture
        pass
    t = ttk.Frame(head)
    t.pack(side="left")
    ttk.Label(t, text=TITLE, font=("Segoe UI Semibold", 16)).pack(anchor="w")
    ttk.Label(t, text="How to use the modding suite", font=("Segoe UI", 11)).pack(anchor="w")
    body = ttk.Frame(w, padding=(16, 0, 16, 0))
    body.pack(fill="both", expand=True)
    text = tk.Text(body, width=86, height=30, wrap="word", font=("Segoe UI", 9), padx=8, pady=8, relief="solid",
                   borderwidth=1)
    sb = ttk.Scrollbar(body, command=text.yview)
    text.configure(yscrollcommand=sb.set)
    import hp2i18n
    if hp2i18n.ru():
        import hp2lang_ru
        text.insert("1.0", hp2lang_ru.HELP)
    else:
        text.insert("1.0", HELP_TEXT)
    text.configure(state="disabled")
    text.pack(side="left", fill="both", expand=True)
    sb.pack(side="right", fill="y")
    foot = ttk.Frame(w, padding=(16, 10, 16, 14))
    foot.pack(fill="x")
    ok = ttk.Button(foot, text="OK", width=12, command=w.destroy)
    ok.pack(side="right")
    w.bind("<Return>", lambda e: w.destroy())
    w.bind("<Escape>", lambda e: w.destroy())
    w.update_idletasks()
    x = app.winfo_rootx() + (app.winfo_width() - w.winfo_width()) // 2
    y = app.winfo_rooty() + (app.winfo_height() - w.winfo_height()) // 2
    w.geometry("+%d+%d" % (max(0, x), max(0, y)))
    ok.focus_set()
    w.grab_set()
    app.wait_window(w)


def show_about(app):
    """Windows' task dialog: the name, the version, who made it and when (a message box where there is none)."""
    title = tr("About - %s") % NAME
    main = "%s\n%s" % (TITLE, NAME)
    content = tr("Version %s\nMade by %s, %s") % (VERSION, AUTHOR, YEAR)
    try:
        import ctypes
        from ctypes import wintypes
        hwnd = int(app.wm_frame(), 16)
        exe = ctypes.windll.kernel32.GetModuleHandleW(None)
        td = ctypes.windll.comctl32.TaskDialog
        td.argtypes = [wintypes.HWND, wintypes.HINSTANCE, wintypes.LPCWSTR, wintypes.LPCWSTR, wintypes.LPCWSTR,
                       ctypes.c_int, ctypes.c_void_p, ctypes.POINTER(ctypes.c_int)]
        frozen = hasattr(sys, "_MEIPASS")
        # the exe's own icon (its first icon group) when frozen, else Windows' information icon
        icon = ctypes.c_void_p(1 if frozen else 0xFFFD)
        pressed = ctypes.c_int(0)
        hr = td(hwnd, exe if frozen else None, title, main, content, 1, icon, ctypes.byref(pressed))
        if hr == 0:
            return
    except (AttributeError, OSError, ValueError):
        pass
    messagebox.showinfo(title, "%s\n\n%s" % (main, content), parent=app)
