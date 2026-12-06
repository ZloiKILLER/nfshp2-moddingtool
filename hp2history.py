"""What the tool changed in the game, the versions before each write, and mods as one file.

Every game file the tool changes keeps the disc's copy beside it (<file>.orig) the first time. Since 0.16 each later
write also keeps the version it replaces, in <game>\\modsuite\\history\\<the file's path under data>\\<time>, the
newest KEEP of them; restoring the disc's keeps the version it replaces too. So any write can be taken back.

A mod package (.hp2mod) is a zip: manifest.json (name, author, version, description, and per file its path under
data, size, SHA-1, and the SHA-1 of the disc's copy it was made over) and the files whole under files/. Installing
one keeps, per file, the version it replaces in <game>\\modsuite\\mods\\<id>\\before, so removing it puts those back.
The installed packages are listed in <game>\\modsuite\\mods.json.
"""

import datetime
import hashlib
import json
import os
import re
import shutil
import zipfile

KEEP = 5                    # versions kept per file
FORMAT = 1                  # the package format
EXT = ".hp2mod"


def data_of(path):
    """(data folder, path under it with / ) of a game file, or (its folder, its name) when no data folder holds it."""
    p = os.path.abspath(path)
    parts = p.replace("\\", "/").split("/")
    for i in range(len(parts) - 2, -1, -1):
        if parts[i].lower() == "data":
            return "/".join(parts[:i + 1]), "/".join(parts[i + 1:])
    return os.path.dirname(p), os.path.basename(p)


def base_of(data):
    """The tool's own folder in the install: <game>\\modsuite (beside data, never in it)."""
    data = os.path.abspath(data)
    if os.path.basename(data).lower() == "data":
        return os.path.join(os.path.dirname(data), "modsuite")
    return os.path.join(data, "modsuite")


def _hist_dir(path):
    data, rel = data_of(path)
    return os.path.join(base_of(data), "history", *rel.split("/"))


def sha1(path):
    h = hashlib.sha1()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def _stamp():
    return datetime.datetime.now().strftime("%Y-%m-%d_%H-%M-%S")


def snapshot(path, why="write"):
    """Keeps the file as it is now among its versions (before a write or a restore). The disc's version needs none:
    <file>.orig is it. Answers the kept copy's path or None."""
    if not os.path.isfile(path) or not os.path.exists(path + ".orig"):
        return None
    d = _hist_dir(path)
    os.makedirs(d, exist_ok=True)
    name = "%s_%s" % (_stamp(), why)
    k, dst = 1, os.path.join(d, name)
    while os.path.exists(dst):
        k += 1
        dst = os.path.join(d, "%s_%d" % (name, k))
    shutil.copy2(path, dst)
    for old in versions(path)[KEEP:]:
        try:
            os.remove(old[1])
        except OSError:
            pass
    return dst


def versions(path):
    """[(when as text, kept copy's path, why)] of a file's earlier versions, newest first."""
    d = _hist_dir(path)
    if not os.path.isdir(d):
        return []
    out = []
    for f in sorted(os.listdir(d), reverse=True):
        m = re.match(r"(\d{4}-\d\d-\d\d)_(\d\d)-(\d\d)-(\d\d)_([a-z]+)", f)
        if m:
            out.append(("%s %s:%s:%s" % m.group(1, 2, 3, 4), os.path.join(d, f), m.group(5)))
    return out


def put_back(path, kept):
    """A kept version back in the file's place; the version there now is kept first."""
    snapshot(path, "restore")
    tmp = path + ".new"
    shutil.copyfile(kept, tmp)
    os.replace(tmp, path)
    try:
        os.remove(kept)
    except OSError:
        pass


def changed_files(data):
    """[path under data] of every file the tool changed (it keeps <file>.orig), sorted."""
    out = []
    for root, dirs, files in os.walk(data):
        for f in files:
            if f.endswith(".orig") and os.path.isfile(os.path.join(root, f[:-5])):
                out.append(os.path.relpath(os.path.join(root, f[:-5]), data).replace("\\", "/"))
    return sorted(out)


def folder_size(d):
    n = 0
    for root, dirs, files in os.walk(d):
        for f in files:
            try:
                n += os.path.getsize(os.path.join(root, f))
            except OSError:
                pass
    return n


def history_size(data):
    return folder_size(os.path.join(base_of(data), "history"))


def clear_history(data):
    shutil.rmtree(os.path.join(base_of(data), "history"), ignore_errors=True)


# ---- packages ----------------------------------------------------------------------------------------------------------

def make_package(data, out, files, name, author="", version="1.0", description="", tool=""):
    """Writes a package of the given files (paths under data) as they are now. Answers the manifest."""
    entries = []
    for rel in files:
        p = os.path.join(data, *rel.split("/"))
        orig = p + ".orig"
        entries.append({"path": rel, "size": os.path.getsize(p), "sha1": sha1(p),
                        "disc_sha1": sha1(orig) if os.path.exists(orig) else None})
    man = {"format": FORMAT, "name": name, "author": author, "version": version, "description": description,
           "made": datetime.datetime.now().isoformat(timespec="seconds"), "tool": tool, "files": entries}
    tmp = out + ".new"
    with zipfile.ZipFile(tmp, "w", zipfile.ZIP_DEFLATED, compresslevel=6) as z:
        z.writestr("manifest.json", json.dumps(man, indent=1))
        for e in entries:
            z.write(os.path.join(data, *e["path"].split("/")), "files/" + e["path"])
    os.replace(tmp, out)
    return man


def read_package(path):
    with zipfile.ZipFile(path) as z:
        man = json.loads(z.read("manifest.json").decode("utf-8"))
    if man.get("format", 0) > FORMAT:
        raise ValueError("%s is of a newer format (%s): update the modding suite" % (path, man.get("format")))
    for e in man.get("files", []):
        rel = e["path"]
        if rel.startswith("/") or ".." in rel.split("/") or ":" in rel:
            raise ValueError("%s: a file outside the game (%s)" % (path, rel))
    return man


def check_package(data, man):
    """Per file: (path, what happens): "new" (no such file), "same" (already this), "over the disc's", or
    "over a change" (the file is not the disc's the package was made over: yours or another mod's)."""
    out = []
    for e in man["files"]:
        p = os.path.join(data, *e["path"].split("/"))
        if not os.path.exists(p):
            out.append((e["path"], "new"))
            continue
        now = sha1(p)
        if now == e["sha1"]:
            out.append((e["path"], "same"))
        elif os.path.exists(p + ".orig") or (e.get("disc_sha1") and now != e["disc_sha1"]):
            out.append((e["path"], "over a change"))
        else:
            out.append((e["path"], "over the original"))
    return out


def _mods_path(data):
    return os.path.join(base_of(data), "mods.json")


def installed(data):
    p = _mods_path(data)
    if not os.path.isfile(p):
        return []
    try:
        return json.load(open(p, encoding="utf-8"))
    except (OSError, ValueError):
        return []


def _save_installed(data, mods):
    p = _mods_path(data)
    os.makedirs(os.path.dirname(p), exist_ok=True)
    tmp = p + ".new"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(mods, f, indent=1)
    os.replace(tmp, p)


def install(data, path, log=print):
    """Puts a package's files into the game: each changed file keeps the disc's (.orig) and the version it replaces
    (to put back on removal). Answers the record of the installed package."""
    man = read_package(path)
    mid = "%s_%s" % (re.sub(r"[^A-Za-z0-9]+", "_", man.get("name") or "mod")[:40], _stamp())
    before_dir = os.path.join(base_of(data), "mods", mid, "before")
    rec = {"id": mid, "name": man.get("name"), "version": man.get("version"), "author": man.get("author"),
           "installed": datetime.datetime.now().isoformat(timespec="seconds"), "package": os.path.basename(path),
           "files": []}
    with zipfile.ZipFile(path) as z:
        for e in man["files"]:
            rel = e["path"]
            p = os.path.join(data, *rel.split("/"))
            item = {"path": rel, "sha1": e["sha1"]}
            if not os.path.exists(p):
                item["before"] = "none"
                os.makedirs(os.path.dirname(p), exist_ok=True)
            elif not os.path.exists(p + ".orig"):
                item["before"] = "disc"
                shutil.copy2(p, p + ".orig")
            else:
                keep = os.path.join(before_dir, *rel.split("/"))
                os.makedirs(os.path.dirname(keep), exist_ok=True)
                shutil.copy2(p, keep)
                snapshot(p, "mod")
                item["before"] = "kept"
            tmp = p + ".new"
            with z.open("files/" + rel) as src, open(tmp, "wb") as dst:
                shutil.copyfileobj(src, dst, 1 << 20)
            if sha1(tmp) != e["sha1"]:
                os.remove(tmp)
                raise ValueError("%s: the package's copy is damaged" % rel)
            os.replace(tmp, p)
            rec["files"].append(item)
            log("installed %s" % rel)
    mods = installed(data)
    mods.append(rec)
    _save_installed(data, mods)
    return rec


def changed_since(data, rec):
    """[path] of a package's files that changed after it was installed (by you or a later mod)."""
    out = []
    for f in rec["files"]:
        p = os.path.join(data, *f["path"].split("/"))
        if not os.path.exists(p) or sha1(p) != f["sha1"]:
            out.append(f["path"])
    return out


def remove(data, mid, log=print):
    """Takes an installed package out: each of its files gets back the version it replaced (the disc's, the one kept
    at installation, or no file). The version there now is kept among the file's versions first."""
    mods = installed(data)
    rec = next((m for m in mods if m["id"] == mid), None)
    if rec is None:
        raise ValueError("no installed package %s" % mid)
    before_dir = os.path.join(base_of(data), "mods", mid, "before")
    for f in rec["files"]:
        p = os.path.join(data, *f["path"].split("/"))
        how = f.get("before")
        if how == "none":
            if os.path.exists(p):
                snapshot(p, "unmod")
                os.remove(p)
        elif how == "disc":
            if os.path.exists(p + ".orig"):
                snapshot(p, "unmod")
                os.replace(p + ".orig", p)
        else:
            keep = os.path.join(before_dir, *f["path"].split("/"))
            if os.path.exists(keep):
                snapshot(p, "unmod")
                tmp = p + ".new"
                shutil.copyfile(keep, tmp)
                os.replace(tmp, p)
        log("restored %s" % f["path"])
    shutil.rmtree(os.path.join(base_of(data), "mods", mid), ignore_errors=True)
    _save_installed(data, [m for m in mods if m["id"] != mid])
    return rec
