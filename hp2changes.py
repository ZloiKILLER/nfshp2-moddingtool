"""The Changes & mods section (since 0.16): every file the tool changed in the game with its earlier versions, the
edits not written yet on the other pages, and mods as one file (make a package of your changes, install one, take
it out again). The work is hp2history's."""

import datetime
import os
import tkinter as tk
from tkinter import filedialog, messagebox, ttk

import hp2assets as cli
import hp2files
import hp2history as hist
from hp2i18n import tr


def what_is(rel):
    """A file's part of the game in a few words."""
    up = rel.upper()
    parts = up.split("/")
    if up.startswith("CARS/") and up.endswith("GEOMETRY.GEO"):
        return tr("model of %s") % parts[1]
    if up == "CARS/TEXTURES.TEX":
        return tr("car textures")
    if up == "GLOBAL/GLOBALB.BUN":
        return tr("physics, car names, shared textures")
    if up.startswith("TRACKS/TRACKB"):
        return tr("track %s") % os.path.splitext(parts[-1])[0][6:]
    if up.startswith("LANGUAGES/") or up.endswith(".LANG"):
        return tr("texts: %s") % os.path.splitext(parts[-1])[0].lower()
    if up.startswith("FRONTEND/") or up.startswith("FRONTB"):
        return tr("menus")
    kind = hp2files.KIND.get(os.path.splitext(rel)[1])
    return tr(kind[0]) if kind else ""


def _size(n):
    for unit in ("bytes", "KB", "MB", "GB"):
        if n < 1024 or unit == "GB":
            return ("%d %s" % (n, tr(unit))) if unit == "bytes" else ("%.1f %s" % (n, tr(unit)))
        n /= 1024.0


def pending(app):
    """[(page, what, write)] of the edits made on the pages and not written into the game yet."""
    out = []
    g = getattr(app, "garage", None)
    if g is not None:
        types = sorted(set(g.phys) | set(g.texts))
        if types:
            out.append(("Garage", tr("physics or texts of %s") % ", ".join(types), g.write))
    po = getattr(app, "page_objs", {})
    t = po.get("Car physics")
    if t is not None and t.pending:
        out.append(("Car physics", tr("%d car types: %s") % (len(t.pending), ", ".join(sorted(t.pending))[:80]), t.write))
    t = po.get("Texts")
    if t is not None and t.pending:
        out.append(("Texts", tr("%d lines") % len(t.pending), t.write))
    t = po.get("Menu screens")
    if t is not None and t.dirty:
        out.append(("Menu screens", ", ".join(sorted(t.dirty)), t.write))
    t = po.get("Music")
    if t is not None and t.dirty:
        out.append(("Music", "changed tracks in JUKEBOXM.JBC", t.write))
    t = po.get("Sounds")
    if t is not None and t.dirty:
        out.append(("Sounds", tr("replaced sounds in %s") % t.source.get(), t.write))
    t = getattr(po.get("Underground car"), "donor", None)
    if t is not None and t.result is not None:
        out.append(("Underground car", "%s as %s" % (t.result.donor, t.result.target), t.save))
    return out


class ChangesPage:
    def __init__(self, app, pages):
        self.app = app
        self.build_changes(pages)
        self.build_packages(pages)

    # ---- Changes ----------------------------------------------------------------------------------------------------------

    def build_changes(self, pages):
        f = ttk.Frame(pages)
        pages.add(f, text="Changes")
        self.changes_frame = f
        top = ttk.Frame(f)
        top.pack(fill="x")
        self.summary = ttk.Label(top, text="", style="Title.TLabel")
        self.summary.pack(side="left")
        self.hist_note = ttk.Label(top, text="", style="Muted.TLabel")
        self.hist_note.pack(side="left", padx=12)
        ttk.Button(top, text="Clear history…", command=self.clear_versions).pack(side="right")
        ttk.Button(top, text="Refresh", command=self.load_changes).pack(side="right", padx=6)
        # the edits not written yet (shown when there are some)
        self.pend = ttk.Frame(f, style="Card.TFrame", padding=(12, 8))
        head = ttk.Frame(self.pend, style="Card.TFrame")
        head.pack(fill="x")
        ttk.Label(head, text="UNSAVED CHANGES", style="CardMuted.TLabel").pack(side="left")
        ttk.Button(head, text="Save all", style="Accent.TButton", command=self.write_all).pack(side="right")
        self.pend_rows = ttk.Frame(self.pend, style="Card.TFrame")
        self.pend_rows.pack(fill="x", pady=(6, 0))
        # the files
        main = self.files_frame = ttk.Frame(f)
        main.pack(fill="both", expand=True, pady=(10, 0))
        side = ttk.Frame(main, width=round(238 * getattr(self.app, "ui_scale", 1.0)))
        side.pack(side="right", fill="y", padx=(14, 0))
        side.pack_propagate(False)
        ttk.Label(side, text="SELECTED FILE", style="Head.TLabel").pack(anchor="w")
        self.file_note = ttk.Label(side, text="Select a file, or expand it to pick an earlier version.",
                                   style="Muted.TLabel", wraplength=228, justify="left")
        self.file_note.pack(anchor="w", pady=(4, 10))
        self.b_version = ttk.Button(side, text="Restore this version", command=self.put_version)
        self.b_version.pack(fill="x", pady=2)
        self.b_disc = ttk.Button(side, text="Restore original", style="Danger.TButton", command=self.put_disc)
        self.b_disc.pack(fill="x", pady=2)
        ttk.Button(side, text="Show in folder", command=self.reveal).pack(fill="x", pady=(14, 2))
        ttk.Label(side, text=(tr("Every save keeps the version it replaces (the newest %d per file) and the original "
                              "(.orig), so any save can be undone.")) % hist.KEEP, style="Muted.TLabel", wraplength=228,
                  justify="left").pack(anchor="w", pady=(14, 0))
        ttk.Button(side, text="Restore all originals…", style="Danger.TButton",
                   command=self.put_all_disc).pack(side="bottom", fill="x")
        tf = ttk.Frame(main)
        tf.pack(side="left", fill="both", expand=True)
        cols = (("what", "DESCRIPTION", 170), ("when", "CHANGED", 112), ("size", "SIZE", 62), ("disc", "ORIGINAL", 70),
                ("mod", "MOD", 90))
        self.tree = ttk.Treeview(tf, columns=[c for c, _, _ in cols], selectmode="browse")
        self.tree.heading("#0", text="FILE")
        self.tree.column("#0", width=230)
        for c, t, w in cols:
            self.tree.heading(c, text=t)
            self.tree.column(c, width=w, anchor="w")
        sb = ttk.Scrollbar(tf, command=self.tree.yview)
        self.tree.configure(yscrollcommand=sb.set)
        self.tree.pack(side="left", fill="both", expand=True)
        sb.pack(side="right", fill="y")
        self.tree.bind("<<TreeviewSelect>>", lambda e: self.chosen())
        self.list = None            # the head's filter works on the tree, not a list

    def clear(self):
        for tree in (self.tree, self.pkg_tree, self.mods):
            tree.delete(*tree.get_children())
        self.app.head.set_count("Mod packages", None)

    def load(self):
        self.load_changes()
        self.load_packages()

    def load_changes(self):
        try:
            data = self.app.data()
        except SystemExit:
            return
        self.tree.delete(*self.tree.get_children())
        flt = self.app.filters.get("Changes", "").upper()
        mods = {}
        for m in hist.installed(data):
            for f in m["files"]:
                mods[f["path"]] = "%s %s" % (m.get("name") or "", m.get("version") or "")
        files = hist.changed_files(data)
        for rel in files:
            if flt and flt not in rel.upper() and flt not in what_is(rel).upper():
                continue
            p = os.path.join(data, *rel.split("/"))
            when = datetime.datetime.fromtimestamp(os.path.getmtime(p)).strftime("%Y-%m-%d %H:%M")
            iid = self.tree.insert("", "end", iid="f:" + rel, text=rel, values=(
                what_is(rel), when, _size(os.path.getsize(p)), _size(os.path.getsize(p + ".orig")), mods.get(rel, "")))
            for k, (w, kept, why) in enumerate(hist.versions(p)):
                self.tree.insert(iid, "end", iid="v:%s|%s" % (rel, kept), text=tr("   earlier: %s") % w, values=(
                    tr({"write": "before a save", "restore": "before a restore", "mod": "before a mod",
                        "unmod": "before a mod was uninstalled"}.get(why, why)), "", _size(os.path.getsize(kept)), "", ""))
        n = len(files)
        self.summary.configure(text=tr("%d file%s changed from the original") % (n, "" if n == 1 else "s") if n else
                               "All game files are original")
        self.hist_note.configure(text=tr("earlier versions kept: %s") % _size(hist.history_size(data)))
        self.app.head.set_count("Changes", n or None)
        self.fill_pending()
        self.fill_files()
        self.chosen()

    def filter(self, text):
        self.app.filters["Changes"] = text
        self.load_changes()

    def fill_pending(self):
        for w in self.pend_rows.winfo_children():
            w.destroy()
        rows = pending(self.app)
        if not rows:
            self.pend.pack_forget()
            return
        self.pend.pack(fill="x", pady=(10, 0), before=self.files_frame)
        for page, what, write in rows:
            r = ttk.Frame(self.pend_rows, style="Card.TFrame")
            r.pack(fill="x", pady=1)
            ttk.Label(r, text=tr(page), style="Card.TLabel", width=14).pack(side="left")
            ttk.Label(r, text=what, style="CardMuted.TLabel").pack(side="left", padx=8)
            ttk.Button(r, text="Save", command=lambda w=write: self.write_one(w)).pack(side="right")
            ttk.Button(r, text="Open page", command=lambda p=page: self.app.show_page(p)).pack(side="right", padx=4)

    def fill_files(self):
        """The package maker's list follows the changed files."""
        if hasattr(self, "pkg_tree"):
            try:
                files = hist.changed_files(self.app.data())
            except SystemExit:
                files = []
            keep = {i for i in self.pkg_tree.get_children() if self.pkg_tree.set(i, "take") == "no"}
            self.pkg_tree.delete(*self.pkg_tree.get_children())
            for rel in files:
                self.pkg_tree.insert("", "end", iid=rel, text=rel, values=("no" if rel in keep else "yes",
                                                                            what_is(rel)))

    def write_one(self, write):
        write()
        self.app.after(1500, self.load_changes)

    def write_all(self, writes=None):
        """One page's write after the other: some run as jobs, and the window takes one job at a time."""
        if writes is None:
            writes = [w for _, _, w in pending(self.app)]
        if self.app.busy:
            return self.app.after(300, lambda: self.write_all(writes))
        if not writes:
            return self.app.after(500, self.load_changes)
        writes[0]()
        self.app.after(300, lambda: self.write_all(writes[1:]))

    def selected(self):
        """(path under data, kept version's path or None) of the chosen row, or (None, None)."""
        sel = self.tree.selection()
        if not sel:
            return None, None
        iid = sel[0]
        if iid.startswith("f:"):
            return iid[2:], None
        rel, kept = iid[2:].split("|", 1)
        return rel, kept

    def chosen(self):
        rel, kept = self.selected()
        self.b_version.state(["!disabled"] if kept else ["disabled"])
        self.b_disc.state(["!disabled"] if rel else ["disabled"])
        if not rel:
            self.file_note.configure(text="Select a file, or expand it to pick an earlier version.")
        elif kept:
            self.file_note.configure(text=(tr("%s\n"
                                           "An earlier version: Restore this version makes it the current file "
                                           "again (the current file is kept in its history).")) % rel)
        else:
            n = len(self.tree.get_children("f:" + rel))
            self.file_note.configure(text=tr("%s\n%s; %d earlier version%s kept.") % (
                rel, what_is(rel) or tr("a game file"), n, "" if n == 1 else "s"))

    def put_version(self):
        rel, kept = self.selected()
        if not kept:
            return
        p = os.path.join(self.app.data(), *rel.split("/"))
        if messagebox.askyesno("Restore version", (tr("Restore this earlier version of %s?\n"
                                                      "\n"
                                                      "The current file is kept in its history.")) % rel, parent=self.app):
            self.app.run("restore an earlier %s" % rel, lambda: hist.put_back(p, kept), lambda _: self.reload())

    def put_disc(self):
        rel, _ = self.selected()
        if not rel:
            return
        p = os.path.join(self.app.data(), *rel.split("/"))
        if messagebox.askyesno("Restore original", (tr("Restore the original %s?\n"
                                                       "\n"
                                                       "The current file is kept in its history.")) % rel, parent=self.app):
            self.app.run("restore the original %s" % rel, lambda: cli.restore_file(p), lambda _: self.reload())

    def put_all_disc(self):
        data = self.app.data()
        files = hist.changed_files(data)
        if not files:
            return self.app.say("nothing to restore: all game files are original")
        if not messagebox.askyesno("Restore all originals", (tr("Restore the originals of all %d changed files?\n"
                                                                   "\n"
                                                                   "Each current file is kept in its history, so "
                                                                   "this can be undone file by file.")) % len(files), icon="warning", parent=self.app):
            return

        def work():
            for rel in files:
                cli.restore_file(os.path.join(data, *rel.split("/")))
        self.app.run("restore all originals", work, lambda _: self.reload())

    def reveal(self):
        rel, kept = self.selected()
        if not rel:
            return
        p = kept or os.path.join(self.app.data(), *rel.split("/"))
        import subprocess
        subprocess.Popen(["explorer", "/select,", os.path.normpath(p)])

    def clear_versions(self):
        data = self.app.data()
        size = hist.history_size(data)
        if not size:
            return self.app.say("no earlier versions kept")
        if messagebox.askyesno("Clear history", (tr("Delete the %s of earlier versions kept in %s?\n"
                                                       "\n"
                                                       "The originals (.orig) are kept.")) % (_size(size), os.path.join(hist.base_of(data), "history")),
                               icon="warning", parent=self.app):
            hist.clear_history(data)
            self.load_changes()

    def reload(self):
        """After a file changed under the pages: the game read again, this page with it."""
        self.app.load_game()

    # ---- Mod packages ----------------------------------------------------------------------------------------------------

    def build_packages(self, pages):
        f = ttk.Frame(pages)
        pages.add(f, text="Mod packages")
        ttk.Label(f, text=("Share your changes as one .hp2mod file. Installing a package keeps what it replaces, "
                           "so it can be uninstalled later."), style="Muted.TLabel").pack(anchor="w")
        body = ttk.Frame(f)
        body.pack(fill="both", expand=True, pady=(10, 0))
        body.columnconfigure(0, weight=1, uniform="c")
        body.columnconfigure(1, weight=1, uniform="c")
        body.rowconfigure(0, weight=1)
        # make
        mk = ttk.Frame(body, padding=(0, 0, 10, 0))
        mk.grid(row=0, column=0, sticky="nsew")
        ttk.Label(mk, text="CREATE A PACKAGE", style="Head.TLabel").pack(anchor="w", pady=(0, 6))
        form = ttk.Frame(mk)
        form.pack(fill="x")
        self.pkg = {}
        for r, (key, label, default) in enumerate((("name", "Name", ""), ("author", "Author", ""),
                                                   ("version", "Version", "1.0"))):
            ttk.Label(form, text=label, style="Muted.TLabel").grid(row=r, column=0, sticky="w", pady=2)
            v = tk.StringVar(value=self.app.settings.get("pkg_" + key, default))
            ttk.Entry(form, textvariable=v).grid(row=r, column=1, sticky="ew", pady=2, padx=(8, 0))
            self.pkg[key] = v
        form.columnconfigure(1, weight=1)
        ttk.Label(mk, text="Description", style="Muted.TLabel").pack(anchor="w", pady=(6, 2))
        self.pkg_desc = tk.Text(mk, height=4, wrap="word", font=("Segoe UI", 9))
        self.pkg_desc.pack(fill="x")
        ttk.Label(mk, text="Files (click a row to include or exclude it)", style="Muted.TLabel").pack(anchor="w",
                                                                                                    pady=(8, 2))
        tf = ttk.Frame(mk)
        tf.pack(fill="both", expand=True)
        self.pkg_tree = ttk.Treeview(tf, columns=("take", "what"), selectmode="none", height=8)
        self.pkg_tree.heading("#0", text="FILE")
        self.pkg_tree.heading("take", text="INCLUDED")
        self.pkg_tree.heading("what", text="DESCRIPTION")
        self.pkg_tree.column("#0", width=230)
        self.pkg_tree.column("take", width=80, anchor="center")
        self.pkg_tree.column("what", width=180)
        sb = ttk.Scrollbar(tf, command=self.pkg_tree.yview)
        self.pkg_tree.configure(yscrollcommand=sb.set)
        self.pkg_tree.pack(side="left", fill="both", expand=True)
        sb.pack(side="right", fill="y")
        self.pkg_tree.bind("<Button-1>", self.toggle_file)
        ttk.Button(mk, text="Save package…", style="Accent.TButton", command=self.save_package).pack(
            anchor="e", pady=(8, 0))
        # installed
        ins = ttk.Frame(body, padding=(10, 0, 0, 0))
        ins.grid(row=0, column=1, sticky="nsew")
        row = ttk.Frame(ins)
        row.pack(fill="x", pady=(0, 6))
        ttk.Label(row, text="INSTALLED PACKAGES", style="Head.TLabel").pack(side="left")
        ttk.Button(row, text="Install package…", style="Accent.TButton", command=self.install).pack(side="right")
        tf = ttk.Frame(ins)
        tf.pack(fill="both", expand=True)
        self.mods = ttk.Treeview(tf, columns=("version", "author", "files", "when"), selectmode="browse")
        for c, t, w in (("#0", "NAME", 200), ("version", "VERSION", 70), ("author", "AUTHOR", 110),
                        ("files", "FILES", 50), ("when", "INSTALLED", 130)):
            self.mods.heading(c, text=t)
            self.mods.column(c, width=w)
        sb = ttk.Scrollbar(tf, command=self.mods.yview)
        self.mods.configure(yscrollcommand=sb.set)
        self.mods.pack(side="left", fill="both", expand=True)
        sb.pack(side="right", fill="y")
        self.mods_note = ttk.Label(ins, text="", style="Muted.TLabel", wraplength=460, justify="left")
        self.mods_note.pack(anchor="w", pady=(6, 0))
        self.mods.bind("<<TreeviewSelect>>", lambda e: self.mod_chosen())
        ttk.Button(ins, text="Uninstall package…", style="Danger.TButton", command=self.remove).pack(
            anchor="e", pady=(8, 0))

    def load_packages(self):
        try:
            data = self.app.data()
        except SystemExit:
            return
        self.mods.delete(*self.mods.get_children())
        mods = hist.installed(data)
        for m in mods:
            self.mods.insert("", "end", iid=m["id"], text=m.get("name") or m["id"], values=(
                m.get("version") or "", m.get("author") or "", len(m["files"]), m.get("installed", "").replace("T", " ")))
        self.app.head.set_count("Mod packages", len(mods) or None)
        self.mod_chosen()

    def mod_chosen(self):
        sel = self.mods.selection()
        if not sel:
            self.mods_note.configure(text=("Uninstalling a package restores what it replaced: the originals, or "
                                           "the versions that were there before."))
            return
        m = next((m for m in hist.installed(self.app.data()) if m["id"] == sel[0]), None)
        if m:
            self.mods_note.configure(text="%s: %s" % (m.get("package") or "", ", ".join(f["path"] for f in m["files"])))

    def toggle_file(self, e):
        iid = self.pkg_tree.identify_row(e.y)
        if iid:
            self.pkg_tree.set(iid, "take", "no" if self.pkg_tree.set(iid, "take") == "yes" else "yes")

    def save_package(self):
        files = [i for i in self.pkg_tree.get_children() if self.pkg_tree.set(i, "take") == "yes"]
        if not files:
            return messagebox.showinfo("Package", ("No files to include: change something in the game first, or "
                                                   "include a file from the list."), parent=self.app)
        name = self.pkg["name"].get().strip()
        if not name:
            return messagebox.showinfo("Package", "Enter a package name.", parent=self.app)
        for k, v in self.pkg.items():
            self.app.settings["pkg_" + k] = v.get().strip()
        out = filedialog.asksaveasfilename(title="Save package", defaultextension=hist.EXT,
                                           initialfile="%s%s" % (name.replace(" ", "_"), hist.EXT),
                                           filetypes=[("Modding suite package", "*" + hist.EXT)],
                                           initialdir=self.app.settings.get("out"))
        if not out:
            return
        data = self.app.data()
        desc = self.pkg_desc.get("1.0", "end").strip()
        import hp2about
        meta = (name, self.pkg["author"].get().strip(), self.pkg["version"].get().strip(), desc,
                "%s %s" % (hp2about.NAME, hp2about.VERSION))

        def work():
            man = hist.make_package(data, out, files, *meta)
            print("package %s: %d files, %s" % (out, len(man["files"]), _size(os.path.getsize(out))))
        self.app.run("create package %s" % name, work)

    def install(self, path=None):
        path = path or filedialog.askopenfilename(title="Package to install",
                                                  filetypes=[("Modding suite package", "*" + hist.EXT)],
                                                  initialdir=self.app.settings.get("out"))
        if not path:
            return
        data = self.app.data()
        try:
            man = hist.read_package(path)
            plan = hist.check_package(data, man)
        except (OSError, ValueError, KeyError) as e:
            return messagebox.showerror("Install", "%s\n\n%s" % (path, e), parent=self.app)
        over = [p for p, how in plan if how == "over a change"]
        lines = ["%s  —  %s" % (p, tr(how)) for p, how in plan]
        text = "%s %s%s\n%s\n\n%s" % (man.get("name"), man.get("version") or "",
                                      (tr("  by ") + man["author"]) if man.get("author") else "",
                                      man.get("description") or "", "\n".join(lines[:14]))
        if len(lines) > 14:
            text += tr("\n… and %d more") % (len(lines) - 14)
        if over:
            text += ((tr("\n"
                      "\n"
                      "%d file%s already changed (by you or another mod): the package replaces %s, and "
                      "uninstalling it brings back the current version.")) % (len(over), "" if len(over) == 1 else "s",
                                                                "it" if len(over) == 1 else "them"))
        if not messagebox.askyesno("Install package", text + tr("\n\nInstall it?"), parent=self.app,
                                   icon="warning" if over else "question"):
            return
        self.app.run("install %s" % os.path.basename(path), lambda: hist.install(data, path),
                     lambda rec: rec and self.reload())

    def remove(self):
        sel = self.mods.selection()
        if not sel:
            return self.app.say("select a package first")
        data = self.app.data()
        m = next((m for m in hist.installed(data) if m["id"] == sel[0]), None)
        if not m:
            return
        later = hist.changed_since(data, m)
        text = tr("Uninstall %s? Its %d files go back to what they were before.") % (m.get("name"), len(m["files"]))
        if later:
            text += ((tr("\n"
                      "\n"
                      "Changed since it was installed (by you or a later mod): %s. Those changes are undone too "
                      "(they stay in the files' history).")) % ", ".join(later))
        if messagebox.askyesno("Uninstall package", text, parent=self.app, icon="warning" if later else "question"):
            self.app.run("uninstall %s" % m.get("name"), lambda: hist.remove(data, m["id"]), lambda _: self.reload())
