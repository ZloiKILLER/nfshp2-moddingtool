//! The edits made in the window and not saved yet, and the one save that puts them into the game.
//!
//! Every page lays its edits here instead of writing files. An edit is a function that makes the new bytes of the files it
//! changes; read(path) gives a game file as it will be after saving, with every edit over the disk's copy in the order they
//! were made. So two pages that change the same file (GLOBALB.BUN holds the physics, the menus and pictures) work on each
//! other's edits, a picture put on a car shows on the car before it is saved, and one edit can be dropped with the others
//! kept: those after it are made again on what is left.
//!
//! commit() writes all of them as one change (history::write_files: all the files or none) and forgets them only when it went
//! well. Outside the window (the command line) there is no Stage and read() is the file on the disk.
//!
//! An edit reads its files on the thread it is made on: what it read is how the Stage knows when to make it again.

use std::any::Any;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf, absolute};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::SystemTime;

use parking_lot::{Mutex, ReentrantMutex, RwLock};

use crate::history::{self, base_name, norm, orig};
use crate::line::{Kind, guarded};
use crate::{Fault, Line, Res, fault};

/// A new file this large waits in the temporary folder, not in memory.
pub const SPOOL: usize = 32 << 20;
const UNDO: usize = 100;

pub type Bytes = Arc<Vec<u8>>;
/// The new versions of files.
pub type Files = Vec<(PathBuf, Vec<u8>)>;

static NOW: RwLock<Option<Arc<Stage>>> = RwLock::new(None);
static SERIAL: AtomicU64 = AtomicU64::new(1);

fn serial() -> u64 {
    SERIAL.fetch_add(1, Ordering::Relaxed)
}

/// What a file was when an edit read it: another value whenever it is another file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stamp {
    /// An edit's work: the edit and the time it was made.
    Edit(u64, u64),
    Disk(SystemTime, u64),
    None,
}

#[derive(Default)]
struct Ctx {
    /// The layer an edit being made reads.
    layer: Option<usize>,
    /// What it read.
    heard: Option<HashMap<String, Stamp>>,
    /// The originals of originals().
    orig: Option<HashMap<String, Bytes>>,
}
thread_local! {
    static CTX: RefCell<Ctx> = RefCell::default();
}
/// f with another Ctx for this thread; answers what it read too.
fn inside<T>(c: Ctx, f: impl FnOnce() -> T) -> (T, Ctx) {
    struct Back(Option<Ctx>);
    impl Drop for Back {
        fn drop(&mut self) {
            if let Some(c) = self.0.take() {
                CTX.set(c);
            }
        }
    }
    let mut old = Back(Some(CTX.replace(c)));
    let out = f();
    let used = CTX.replace(old.0.take().unwrap());
    (out, used)
}
fn layer() -> Option<usize> {
    CTX.with_borrow(|c| c.layer)
}

/// A large file waiting in the temporary folder; gone when nothing needs it.
struct Spooled {
    path: PathBuf,
    size: usize,
}
impl Spooled {
    fn new(b: &[u8], name: &str) -> Res<Spooled> {
        static DIR: OnceLock<PathBuf> = OnceLock::new();
        let dir = DIR.get_or_init(|| std::env::temp_dir().join(format!("nfshp2mt_{}", std::process::id())));
        fs::create_dir_all(dir)?;
        let path = dir.join(format!("{}_{name}", serial()));
        fs::write(&path, b).inspect_err(|_| drop(fs::remove_file(&path)))?;
        Ok(Spooled { path, size: b.len() })
    }
}
impl Drop for Spooled {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
        let _ = self.path.parent().map(fs::remove_dir); // the last one takes the folder
    }
}

/// Bytes kept for later: in memory, or on the disk when they are large.
#[derive(Clone)]
pub struct Held(Keep);
#[derive(Clone)]
enum Keep {
    Mem(Bytes),
    Disk(Arc<Spooled>),
}
impl Held {
    pub fn new(b: Vec<u8>, name: &Path) -> Res<Held> {
        Ok(Held(if b.len() >= SPOOL {
            Keep::Disk(Arc::new(Spooled::new(&b, &base_name(name))?))
        } else {
            Keep::Mem(Arc::new(b))
        }))
    }
    pub fn get(&self) -> Res<Bytes> {
        match &self.0 {
            Keep::Mem(b) => Ok(b.clone()),
            Keep::Disk(s) => Ok(Arc::new(fs::read(&s.path)?)),
        }
    }
    pub fn len(&self) -> usize {
        match &self.0 {
            Keep::Mem(b) => b.len(),
            Keep::Disk(s) => s.size,
        }
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

type Maker = dyn Fn() -> Res<Files> + Send + Sync;

/// An edit: what the pages lay on the Stage.
pub struct Edit {
    pub key: String,
    pub label: Line,
    pub kind: &'static str,
    /// The page it belongs to.
    pub page: &'static str,
    /// Its files are large and it is sure to change them: it is not made only to answer whether they are changed.
    pub large: bool,
    /// The page's own form of it (the fields it changes).
    value: Option<Arc<dyn Any + Send + Sync>>,
    make: Box<Maker>,
    paths: Mutex<HashMap<String, PathBuf>>,
    last: bool,
    id: u64,
    /// The edits as they were before it was laid.
    before: Mutex<Option<Vec<Laid>>>,
    made: Mutex<Made>,
}
/// An edit on the Stage.
pub type Laid = Arc<Edit>;

#[derive(Default)]
struct Made {
    /// What the result was made from.
    seen: Option<Vec<(String, Stamp)>>,
    out: HashMap<String, Held>,
    serial: u64,
    error: Option<Fault>,
}

impl Edit {
    /// `make` gives the new versions of the files (of `paths`, or more), reading the game with read().
    pub fn new(
        key: impl Into<String>, label: Line, paths: impl IntoIterator<Item = PathBuf>,
        make: impl Fn() -> Res<Files> + Send + Sync + 'static,
    ) -> Edit {
        let paths = paths.into_iter().map(|p| (norm(&p), absolute(&p).unwrap_or(p))).collect();
        Edit {
            key: key.into(),
            label,
            kind: "",
            page: "",
            large: false,
            value: None,
            make: Box::new(make),
            paths: Mutex::new(paths),
            last: false,
            id: serial(),
            before: Mutex::default(),
            made: Mutex::default(),
        }
    }
    /// An edit that is these very files, whatever lies under it.
    pub fn files(key: impl Into<String>, label: Line, files: Vec<(PathBuf, Held)>) -> Edit {
        let e = Edit::new(key, label, files.iter().map(|f| f.0.clone()), || unreachable!("it is made already and reads nothing"));
        let out = files.into_iter().map(|(p, h)| (norm(&p), h)).collect();
        *e.made.lock() = Made { seen: Some(Vec::new()), out, serial: serial(), error: None };
        e
    }
    pub fn kind(self, kind: &'static str) -> Edit {
        Edit { kind, ..self }
    }
    pub fn page(self, page: &'static str) -> Edit {
        Edit { page, ..self }
    }
    pub fn large(self) -> Edit {
        Edit { large: true, ..self }
    }
    /// Laid at the end even when one of its key is there.
    pub fn last(self) -> Edit {
        Edit { last: true, ..self }
    }
    pub fn value(self, v: impl Any + Send + Sync) -> Edit {
        Edit { value: Some(Arc::new(v)), ..self }
    }
    pub fn error(&self) -> Option<Fault> {
        self.made.lock().error.clone()
    }
    pub fn paths(&self) -> Vec<PathBuf> {
        self.paths.lock().values().cloned().collect()
    }
    fn touches(&self, p: &str) -> bool {
        self.paths.lock().contains_key(p)
    }
}

type Ear = dyn Fn(&BTreeSet<&'static str>, &[PathBuf]) + Send + Sync;

#[derive(Default)]
struct Inner {
    edits: Vec<Laid>,
    past: Vec<Vec<Laid>>,
    future: Vec<Vec<Laid>>,
    /// The edits told of inside together().
    joined: Option<Vec<Laid>>,
}

#[derive(Default)]
pub struct Stage {
    lock: ReentrantMutex<RefCell<Inner>>,
    ears: Mutex<Vec<Arc<Ear>>>,
}

fn is_in(e: &Laid, list: &[Laid]) -> bool {
    list.iter().any(|x| Arc::ptr_eq(x, e))
}
fn not_in(a: &[Laid], b: &[Laid]) -> Vec<Laid> {
    a.iter().filter(|e| !is_in(e, b)).cloned().collect()
}
fn on_disk(p: &str) -> Stamp {
    match fs::metadata(p) {
        Ok(m) => Stamp::Disk(m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()),
        Err(_) => Stamp::None,
    }
}

impl Stage {
    // ---- what the pages read ------------------------------------------------------------------------------------------

    pub fn edits(&self) -> Vec<Laid> {
        self.lock.lock().borrow().edits.clone()
    }
    pub fn is_empty(&self) -> bool {
        self.lock.lock().borrow().edits.is_empty()
    }

    /// The edit of a layer with its work made, made anew when what it read is another by now.
    fn ensure(&self, i: usize) -> Laid {
        let e = self.lock.lock().borrow().edits[i].clone();
        let seen = e.made.lock().seen.clone();
        if seen.is_some_and(|s| s.iter().all(|(p, was)| self.stamp(p, Some(i)) == *was)) {
            return e;
        }
        let ctx = Ctx { layer: Some(i), heard: Some(HashMap::new()), orig: None };
        let (out, used) = inside(ctx, || {
            guarded(|| (e.make)()).and_then(|files| {
                files.into_iter().map(|(p, b)| Ok((norm(&p), Held::new(b, &p)?, p))).collect::<Res<Vec<_>>>()
            })
        });
        let (out, error) = out.map_or_else(|e| (Vec::new(), Some(e)), |o| (o, None));
        for (k, _, p) in &out {
            e.paths.lock().entry(k.clone()).or_insert_with(|| absolute(p).unwrap_or(p.clone()));
        }
        *e.made.lock() = Made {
            seen: Some(used.heard.unwrap_or_default().into_iter().collect()),
            out: out.into_iter().map(|(k, h, _)| (k, h)).collect(),
            serial: serial(),
            error,
        };
        e
    }

    /// The last edit under a layer that makes file p.
    fn top(&self, p: &str, layer: Option<usize>) -> Option<Laid> {
        let edits = self.edits();
        (0..layer.unwrap_or(usize::MAX).min(edits.len()))
            .rev()
            .filter(|&i| edits[i].touches(p))
            .map(|i| self.ensure(i))
            .find(|e| e.made.lock().out.contains_key(p))
    }
    fn stamp(&self, p: &str, layer: Option<usize>) -> Stamp {
        match self.top(p, layer) {
            Some(e) => Stamp::Edit(e.id, e.made.lock().serial),
            None => on_disk(p),
        }
    }
    /// The file as edited; none: it is the disk's.
    fn value(&self, path: &Path) -> Option<Held> {
        let (p, _one) = (norm(path), self.lock.lock());
        let new = CTX.with_borrow(|c| c.heard.as_ref().is_some_and(|h| !h.contains_key(&p)));
        if new {
            let s = self.stamp(&p, layer());
            CTX.with_borrow_mut(|c| c.heard.as_mut().unwrap().insert(p.clone(), s));
        }
        self.top(&p, layer()).and_then(|e| e.made.lock().out.get(&p).cloned())
    }

    // ---- the edits ----------------------------------------------------------------------------------------------------

    /// f(kinds, paths) after every change of the edits.
    pub fn listen(&self, f: impl Fn(&BTreeSet<&'static str>, &[PathBuf]) + Send + Sync + 'static) {
        self.ears.lock().push(Arc::new(f));
    }
    fn tell(&self, edits: Vec<Laid>) {
        {
            let g = self.lock.lock();
            let mut s = g.borrow_mut();
            if let Some(j) = &mut s.joined {
                j.extend(edits);
                return;
            }
        }
        let kinds = edits.iter().map(|e| e.kind).filter(|k| !k.is_empty()).collect();
        let paths: Vec<PathBuf> = edits.iter().flat_map(|e| e.paths()).collect::<BTreeSet<_>>().into_iter().collect();
        let ears = self.ears.lock().clone();
        ears.iter().for_each(|f| f(&kinds, &paths));
    }

    pub fn find(&self, key: &str) -> Option<Laid> {
        self.edits().into_iter().find(|e| e.key == key)
    }
    /// The value the edit of that key was laid with.
    pub fn value_of<T: Any + Send + Sync>(&self, key: &str) -> Option<Arc<T>> {
        self.find(key)?.value.clone()?.downcast().ok()
    }

    /// read() gives this thread the game as it is beneath the edit of that key (without one: as it is).
    pub fn below<T>(&self, key: &str, f: impl FnOnce() -> T) -> T {
        let at = self.edits().iter().position(|e| e.key == key).or(layer());
        let orig = CTX.with_borrow(|c| c.orig.clone());
        inside(Ctx { layer: at, heard: None, orig }, f).0
    }

    /// What is laid and dropped in f is one step of undo, told once.
    pub fn together<T>(&self, f: impl FnOnce() -> T) -> T {
        let was = {
            let g = self.lock.lock();
            let mut s = g.borrow_mut();
            if s.joined.is_some() {
                None
            } else {
                s.mark();
                s.joined = Some(Vec::new());
                Some(s.edits.clone())
            }
        };
        let out = f();
        if let Some(was) = was {
            let told = {
                let g = self.lock.lock();
                let mut s = g.borrow_mut();
                if same_list(&s.edits, &was) {
                    s.past.pop();
                }
                s.joined.take().unwrap_or_default()
            };
            if !told.is_empty() {
                self.tell(told);
            }
        }
        out
    }

    /// An edit made now, on this thread; says why when it cannot be.
    pub fn settle(&self, e: &Laid) -> Res<()> {
        {
            let _one = self.lock.lock();
            let at = self.edits().iter().position(|x| Arc::ptr_eq(x, e));
            if let Some(i) = at {
                self.ensure(i);
            }
        }
        e.error().map_or(Ok(()), |f| Err(f.of(Kind::CantApply)))
    }

    /// An edit just laid is not wanted after all: the edits as they were before it.
    pub fn take_back(&self, e: &Laid) {
        let moved = {
            let g = self.lock.lock();
            let mut s = g.borrow_mut();
            let Some(before) = e.before.lock().clone().filter(|_| is_in(e, &s.edits)) else { return };
            if s.past.last().is_some_and(|p| same_list(p, &before)) {
                s.past.pop();
            }
            let now = std::mem::replace(&mut s.edits, before);
            [not_in(&now, &s.edits), not_in(&s.edits, &now)].concat()
        };
        self.tell(moved);
    }

    /// An edit laid down, or the one of that key made anew in its place.
    pub fn put(&self, e: Edit) -> Laid {
        let e = Arc::new(e);
        let told = {
            let g = self.lock.lock();
            let mut s = g.borrow_mut();
            *e.before.lock() = Some(s.edits.clone());
            s.mark();
            let at = s.edits.iter().position(|x| x.key == e.key);
            match at {
                Some(i) if !e.last => vec![std::mem::replace(&mut s.edits[i], e.clone()), e.clone()],
                Some(i) => {
                    let old = s.edits.remove(i);
                    s.edits.push(e.clone());
                    vec![old, e.clone()]
                }
                None => {
                    s.edits.push(e.clone());
                    vec![e.clone()]
                }
            }
        };
        self.tell(told);
        e
    }

    fn forget_some(&self, gone: impl Fn(&Edit) -> bool) {
        let told = {
            let g = self.lock.lock();
            let mut s = g.borrow_mut();
            let told: Vec<Laid> = s.edits.iter().filter(|e| gone(e)).cloned().collect();
            if told.is_empty() {
                return;
            }
            s.mark();
            s.edits.retain(|e| !is_in(e, &told));
            told
        };
        self.tell(told);
    }
    /// These edits forgotten.
    pub fn drop_keys(&self, keys: &[&str]) {
        self.forget_some(|e| keys.contains(&e.key.as_str()));
    }
    pub fn drop_all(&self) {
        self.forget_some(|_| true);
    }
    /// Everything dropped with no way back and nobody told: another game folder.
    pub fn forget(&self) {
        *self.lock.lock().borrow_mut() = Inner::default();
    }

    pub fn can_undo(&self) -> bool {
        !self.lock.lock().borrow().past.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.lock.lock().borrow().future.is_empty()
    }
    fn step(&self, back: bool) {
        let moved = {
            let g = self.lock.lock();
            let mut s = g.borrow_mut();
            let Some(to) = (if back { s.past.pop() } else { s.future.pop() }) else { return };
            let was = s.edits.clone();
            if back { &mut s.future } else { &mut s.past }.push(was.clone());
            s.edits = to;
            [not_in(&was, &s.edits), not_in(&s.edits, &was)].concat()
        };
        self.tell(moved);
    }
    pub fn undo(&self) {
        self.step(true);
    }
    pub fn redo(&self) {
        self.step(false);
    }

    // ---- the save -----------------------------------------------------------------------------------------------------

    /// Every edit written into the game as one change. Answers the paths written; on an error nothing is written and every
    /// edit stays.
    pub fn commit(&self) -> Res<Vec<PathBuf>> {
        let (now, files) = {
            let _one = self.lock.lock();
            let now: Vec<Laid> = (0..self.edits().len()).map(|i| self.ensure(i)).collect();
            if let Some((e, f)) = now.iter().find_map(|e| e.error().map(|f| (e, f))) {
                return Err(fault!("%s: %s", &e.label, f).of(Kind::CantApply));
            }
            let (mut files, mut at): (Vec<(PathBuf, Held)>, HashMap<String, usize>) = Default::default();
            for e in &now {
                let (paths, made) = (e.paths.lock(), e.made.lock());
                for (p, h) in &made.out {
                    match at.get(p) {
                        Some(&i) => files[i].1 = h.clone(),
                        None => {
                            at.insert(p.clone(), files.len());
                            files.push((paths[p].clone(), h.clone()));
                        }
                    }
                }
            }
            (now, files)
        };
        let wrote = history::try_write_files(files.iter().map(|(p, h)| Ok((p.clone(), h.get()?))), "write")?;
        {
            let g = self.lock.lock();
            let mut s = g.borrow_mut();
            s.edits.retain(|e| !is_in(e, &now));
            (s.past, s.future) = Default::default();
        }
        self.tell(now);
        Ok(wrote)
    }
}

fn same_list(a: &[Laid], b: &[Laid]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| Arc::ptr_eq(x, y))
}

impl Inner {
    fn mark(&mut self) {
        if self.joined.is_none() {
            self.past.push(self.edits.clone());
            let over = self.past.len().saturating_sub(UNDO);
            self.past.drain(..over);
            self.future.clear();
        }
    }
}

// ---- the game's files as they will be after saving ----------------------------------------------------------------------

/// The Stage read() goes through from now on; none: the disk.
pub fn use_stage(s: Option<Arc<Stage>>) {
    *NOW.write() = s;
}
pub fn current() -> Option<Arc<Stage>> {
    NOW.read().clone()
}
fn edited_value(path: &Path) -> Option<Held> {
    current().and_then(|s| s.value(path))
}

/// In f, on this thread, the originals (<file>.orig) are these and no others: what puts a car's own parts back from the
/// originals puts them in from another set of files.
pub fn originals<T>(files: Vec<(PathBuf, Bytes)>, f: impl FnOnce() -> T) -> T {
    let mine = files.into_iter().map(|(p, b)| (norm(&orig(&p)), b)).collect();
    let old = CTX.with_borrow_mut(|c| c.orig.replace(mine));
    let out = f();
    CTX.with_borrow_mut(|c| c.orig = old);
    out
}
/// Of an original inside originals(): it, or that there is none.
fn given_original(path: &Path) -> Option<Option<Bytes>> {
    if path.extension().is_none_or(|e| e != "orig") {
        return None;
    }
    CTX.with_borrow(|c| c.orig.as_ref().map(|o| o.get(&norm(path)).cloned()))
}

/// A game file's bytes with the edits not saved yet.
pub fn read(path: &Path) -> Res<Bytes> {
    if let Some(Some(b)) = given_original(path) {
        return Ok(b);
    }
    match edited_value(path) {
        Some(h) => h.get(),
        None => read_disk(path),
    }
}
/// A file as the disk has it.
pub fn read_disk(path: &Path) -> Res<Bytes> {
    match fs::read(path) {
        Ok(b) => Ok(Arc::new(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(fault!("%s is not there.", path.display().to_string())),
        Err(e) => Err(e.into()),
    }
}
/// A file's bytes as the original has them: <file>.orig, or the file itself while nothing of it was ever saved.
pub fn original(path: &Path) -> Res<Bytes> {
    let o = orig(path);
    read_disk(if o.is_file() { &o } else { path })
}

/// The file has edits not saved yet.
pub fn edited(path: &Path) -> bool {
    let Some(s) = current() else { return false };
    let p = norm(path);
    // (the jukebox is 190 MB)
    if layer().is_none() && s.edits().iter().any(|e| e.large && e.touches(&p)) {
        return true;
    }
    s.value(path).is_some()
}
pub fn size(path: &Path) -> Res<u64> {
    Ok(match edited_value(path) {
        Some(h) => h.len() as u64,
        None => fs::metadata(path)?.len(),
    })
}
pub fn exists(path: &Path) -> bool {
    match given_original(path) {
        Some(b) => b.is_some(),
        None if edited(path) => !edited_value(path).is_some_and(|h| history::none(path, h.len())),
        None => path.is_file(),
    }
}
/// The file is not the original: saved so before, or edited now.
pub fn changed(path: &Path) -> bool {
    edited(path) || orig(path).exists()
}
/// Another value whenever the file as read() gives it is another.
pub fn stamp(path: &Path) -> Stamp {
    match current() {
        Some(s) => {
            let _one = s.lock.lock();
            s.stamp(&norm(path), layer())
        }
        None => on_disk(&norm(path)),
    }
}

/// A file on the disk with what read() gives, for code that opens a path: the game's own, or a copy in the temporary folder
/// while it is edited (good as long as the edit stands).
pub fn real_path(path: &Path) -> Res<PathBuf> {
    let Some(s) = current() else { return Ok(path.to_path_buf()) };
    let (p, _one) = (norm(path), s.lock.lock());
    s.value(path);
    let Some(e) = s.top(&p, layer()) else { return Ok(path.to_path_buf()) };
    let mut made = e.made.lock();
    let h = made.out.get_mut(&p).expect("what top() found");
    if let Keep::Mem(b) = &h.0 {
        *h = Held(Keep::Disk(Arc::new(Spooled::new(b, &base_name(path))?)));
    }
    match &h.0 {
        Keep::Disk(d) => Ok(d.path.clone()),
        Keep::Mem(_) => unreachable!(),
    }
}

/// read() gives this thread the disk's files in f (the car as the game has it now).
pub fn disk_only<T>(f: impl FnOnce() -> T) -> T {
    let orig = CTX.with_borrow(|c| c.orig.clone());
    inside(Ctx { layer: Some(0), heard: None, orig }, f).0
}

/// The names in a folder of the game, with the files an edit adds to it.
pub fn listdir(folder: &Path) -> Res<Vec<String>> {
    let mut names: Vec<String> = fs::read_dir(folder)?.flatten().map(|e| e.file_name().to_string_lossy().into()).collect();
    if let Some(s) = current() {
        let (f, _one) = (norm(folder), s.lock.lock());
        for (i, e) in s.edits().iter().enumerate() {
            for p in e.paths().iter().filter(|p| p.parent().is_some_and(|d| norm(d) == f)) {
                let name = base_name(p);
                if !names.iter().any(|n| n.eq_ignore_ascii_case(&name)) && s.ensure(i).made.lock().out.contains_key(&norm(p)) {
                    names.push(name);
                }
            }
        }
    }
    Ok(names)
}
