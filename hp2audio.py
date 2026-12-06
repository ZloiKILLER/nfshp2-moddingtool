"""Music files of any usual kind for the tool: WAV, MP3, OGG (Vorbis, Opus), FLAC and AIFF read as samples (libsndfile,
through soundfile; WAV by hp2sound's own reader first), and their tags (artist, title, album, genre) read without any
other library: ID3v2 / ID3v1 for MP3 by the code here, the rest as libsndfile gives them (Vorbis comments, WAV's
LIST INFO, AIFF's chunks). game_text() turns a tag into what a Jukebox name can hold.
"""
import os
import re
import struct
import unicodedata

import numpy as np

EXTS = (".wav", ".mp3", ".ogg", ".oga", ".opus", ".flac", ".aif", ".aiff")
FILETYPES = [("Music files", " ".join("*" + e for e in EXTS)), ("All files", "*.*")]


def is_audio(path):
    return os.path.splitext(path)[1].lower() in EXTS


def read_audio(path):
    """(pcm (n, ch) int16 with 1 or 2 channels, rate) of a music file, as it is."""
    if path.lower().endswith(".wav"):
        import hp2sound
        try:
            return hp2sound.read_wav_any(path)
        except Exception:
            pass                        # float or extensible WAVs: libsndfile reads those
    import soundfile as sf
    try:
        pcm, rate = sf.read(path, dtype="int16", always_2d=True)
    except Exception as e:
        raise ValueError("%s: can't read it (%s)" % (os.path.basename(path), e))
    if not len(pcm):
        raise ValueError("%s: no sound in it" % os.path.basename(path))
    if pcm.shape[1] > 2:
        pcm = pcm[:, :2]                # front left and right
    return np.ascontiguousarray(pcm), rate


# ---- tags ---------------------------------------------------------------------------------------------------------------

# ID3v1's genres by number (and Winamp's to 79), for "(17)" or "17" in a genre frame or v1's byte
ID3_GENRES = (
    "Blues", "Classic Rock", "Country", "Dance", "Disco", "Funk", "Grunge", "Hip Hop", "Jazz", "Metal", "New Age",
    "Oldies", "Other", "Pop", "R&B", "Rap", "Reggae", "Rock", "Techno", "Industrial", "Alternative", "Ska",
    "Death Metal", "Pranks", "Soundtrack", "Euro Techno", "Ambient", "Trip Hop", "Vocal", "Jazz Funk", "Fusion",
    "Trance", "Classical", "Instrumental", "Acid", "House", "Game", "Sound Clip", "Gospel", "Noise", "Alternative Rock",
    "Bass", "Soul", "Punk", "Space", "Meditative", "Instrumental Pop", "Instrumental Rock", "Ethnic", "Gothic",
    "Darkwave", "Techno Industrial", "Electronic", "Pop Folk", "Eurodance", "Dream", "Southern Rock", "Comedy",
    "Cult", "Gangsta", "Top 40", "Christian Rap", "Pop Funk", "Jungle", "Native American", "Cabaret", "New Wave",
    "Psychedelic", "Rave", "Showtunes", "Trailer", "Lo Fi", "Tribal", "Acid Punk", "Acid Jazz", "Polka", "Retro",
    "Musical", "Rock & Roll", "Hard Rock")

_FRAMES = {"TIT2": "title", "TPE1": "artist", "TALB": "album", "TCON": "genre", "TPE2": "albumartist",
           "TT2": "title", "TP1": "artist", "TAL": "album", "TCO": "genre", "TP2": "albumartist"}


def _syncsafe(b):
    return (b[0] << 21) | (b[1] << 14) | (b[2] << 7) | b[3]


def _text_frame(data):
    """The first value of an ID3v2 text frame."""
    if not data:
        return ""
    enc, raw = data[0], data[1:]
    try:
        if enc == 0:
            s = raw.decode("latin-1")
        elif enc == 1:
            s = raw.decode("utf-16")
        elif enc == 2:
            s = raw.decode("utf-16-be")
        else:
            s = raw.decode("utf-8", "replace")
    except UnicodeDecodeError:
        s = raw.decode("latin-1")
    return s.split("\0")[0].strip()


def _id3v2(f):
    f.seek(0)
    head = f.read(10)
    if len(head) < 10 or head[:3] != b"ID3" or head[3] not in (2, 3, 4):
        return {}
    ver, flags, size = head[3], head[5], _syncsafe(head[6:10])
    tag = f.read(size)
    if flags & 0x80 and ver < 4:        # the whole tag unsynchronised
        tag = tag.replace(b"\xff\x00", b"\xff")
    p = 0
    if flags & 0x40 and ver >= 3:       # an extended header
        if ver == 3:
            p = 4 + struct.unpack(">I", tag[:4])[0]
        else:
            p = _syncsafe(tag[:4])
    out = {}
    idlen, hlen = (3, 6) if ver == 2 else (4, 10)
    while p + hlen <= len(tag):
        fid = tag[p:p + idlen]
        if not fid.strip(b"\0") or not fid.isalnum():
            break
        if ver == 2:
            fsize = int.from_bytes(tag[p + 3:p + 6], "big")
            fflags = 0
        elif ver == 3:
            fsize = struct.unpack(">I", tag[p + 4:p + 8])[0]
            fflags = tag[p + 9]
        else:
            fsize = _syncsafe(tag[p + 4:p + 8])
            fflags = tag[p + 9]
        data = tag[p + hlen:p + hlen + fsize]
        p += hlen + fsize
        key = _FRAMES.get(fid.decode("latin-1"))
        if not key or key in out:
            continue
        if ver == 3 and fflags & 0xC0:  # compressed or encrypted
            continue
        if ver == 4:
            if fflags & 0x0C:           # compressed or encrypted
                continue
            if fflags & 0x01:           # a data length before the text
                data = data[4:]
            if fflags & 0x02:
                data = data.replace(b"\xff\x00", b"\xff")
        v = _text_frame(data)
        if v:
            out[key] = v
    return out


def _id3v1(f):
    try:
        f.seek(-128, 2)
    except OSError:
        return {}
    t = f.read(128)
    if t[:3] != b"TAG":
        return {}

    def s(a, b):
        return t[a:b].split(b"\0")[0].decode("latin-1").strip()
    out = {k: v for k, v in (("title", s(3, 33)), ("artist", s(33, 63)), ("album", s(63, 93))) if v}
    if t[127] < len(ID3_GENRES):
        out["genre"] = ID3_GENRES[t[127]]
    return out


def _genre(g):
    """ID3's genre forms ("(17)", "(17)Rock", "17", "Rock") as a name."""
    g = g.strip()
    m = re.match(r"^\((\d+)\)(.*)$", g)
    if m:
        rest = m.group(2).strip()
        if rest:
            return rest
        n = int(m.group(1))
        return ID3_GENRES[n] if n < len(ID3_GENRES) else ""
    if g.isdigit():
        n = int(g)
        return ID3_GENRES[n] if n < len(ID3_GENRES) else ""
    return g


def read_tags(path):
    """{artist, title, album, genre} a music file's tags give (missing ones absent)."""
    out = {}
    if path.lower().endswith(".mp3"):
        try:
            with open(path, "rb") as f:
                out = _id3v2(f)
                for k, v in _id3v1(f).items():
                    out.setdefault(k, v)
        except OSError:
            pass
    if not all(k in out for k in ("title", "artist", "album", "genre")):
        try:
            import soundfile as sf
            with sf.SoundFile(path) as f:
                meta = f.copy_metadata()
            for k in ("title", "artist", "album", "genre"):
                if meta.get(k, "").strip():
                    out.setdefault(k, meta[k].strip())
        except Exception:
            pass
    if "artist" not in out and out.get("albumartist"):
        out["artist"] = out["albumartist"]
    out.pop("albumartist", None)
    if "genre" in out:
        out["genre"] = _genre(out["genre"])
    return {k: v for k, v in out.items() if v}


# ---- what a Jukebox name can hold -----------------------------------------------------------------------------------------

_CYR = dict(zip("абвгдеёжзийклмнопрстуфхцчшщъыьэюя",
                ["a", "b", "v", "g", "d", "e", "yo", "zh", "z", "i", "y", "k", "l", "m", "n", "o", "p", "r", "s", "t",
                 "u", "f", "kh", "ts", "ch", "sh", "shch", "", "y", "", "e", "yu", "ya"]))
_CYR.update({"і": "i", "ї": "yi", "є": "ye", "ґ": "g", "ў": "u"})
_SAME = {"‘": "'", "’": "'", "‚": "'", "‛": "'", "′": "'", "“": '"', "”": '"',
         "„": '"', "″": '"', "–": " ", "—": " ", "‒": " ", "‐": " ", "‑": " ",
         "−": " ", "…": "...", " ": " ", "«": '"', "»": '"', "-": " ",
         "ł": "l", "Ł": "L", "đ": "d", "Đ": "D", "ı": "i", "œ": "oe", "Œ": "OE"}


def game_text(s):
    """s as a Jukebox name field holds it: Latin letters (Cyrillic transliterated, accents kept where the game's
    Latin-1 has them, dropped where not), no '-' (the game splits names on it), no control characters."""
    out = []
    for ch in s:
        if ch in _SAME:
            out.append(_SAME[ch])
            continue
        low = ch.lower()
        if low in _CYR:
            t = _CYR[low]
            out.append(t.capitalize() if ch != low else t)
            continue
        if ord(ch) < 32:
            out.append(" ")
            continue
        try:
            ch.encode("latin-1")
            out.append(ch)
            continue
        except UnicodeEncodeError:
            pass
        base = "".join(c for c in unicodedata.normalize("NFKD", ch) if not unicodedata.combining(c))
        try:
            base.encode("latin-1")
            out.append(base)
        except UnicodeEncodeError:
            pass                        # a letter of no Latin form: left out
    return re.sub(r"\s+", " ", "".join(out)).strip()


def title_of_file(path):
    """A title from a file's name: "Artist - Title" gives (artist, title), else ("", name)."""
    stem = os.path.splitext(os.path.basename(path))[0]
    stem = re.sub(r"^\d{1,3}[ ._-]+", "", stem).replace("_", " ").strip()      # a leading track number
    if " - " in stem:
        a, t = stem.split(" - ", 1)
        return a.strip(), t.strip()
    return "", stem
