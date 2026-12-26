//! Notes (`.txt`) and to-do lists (`.todo`): plain files directly in Documents\Notes (ADR 0007). In a list a line `- text` is
//! open and `+ text` is done; other lines are left alone. One worker does all reading and writing, in the order asked for.

use std::cmp::Reverse;
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime};

use windows::Win32::Foundation::{ERROR_DISK_FULL, ERROR_FILE_NOT_FOUND, ERROR_HANDLE_DISK_FULL, ERROR_LOCK_VIOLATION, ERROR_PATH_NOT_FOUND, ERROR_SHARING_VIOLATION, HWND};
use windows::Win32::Globalization::{CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar, WC_NO_BEST_FIT_CHARS, WideCharToMultiByte};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_SYSTEM, REPLACE_FILE_FLAGS, ReplaceFileW,
};
use windows::Win32::UI::Shell::{
    FO_DELETE, FOF_ALLOWUNDO, FOF_SILENT, FOF_WANTNUKEWARNING, FOLDERID_Documents, KF_FLAG_DONT_VERIFY, SHFILEOPSTRUCTW, SHFileOperationW, SHGetKnownFolderPath,
};
use windows::core::{BOOL, PCSTR, PCWSTR};

use crate::messages::WM_APP_NOTES;
use crate::ui::strings as s;
use crate::win::{com_thread, post_box, pwstr_to_string, wide};

/// So much of a file is read; a longer list is not changed.
const PART: usize = 64 * 1024;
const NAME_MAX: usize = 80;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub todo: bool,
    pub time: SystemTime,
    /// Only online: reading it would download it.
    pub cloud: bool,
    /// The list offered while there is none; its file does not exist yet.
    pub new: bool,
    /// None until it has been read.
    pub about: Option<About>,
}

/// What the second line of an entry is made of.
#[derive(Clone, Debug, PartialEq)]
pub enum About {
    Done(usize, usize),
    /// The only line below the title.
    Line(String),
    More(usize),
    Date,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Todo {
    pub line: usize,
    pub text: String,
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    /// `more`: only the beginning of a long file.
    Text { text: String, more: bool },
    Todos { items: Vec<Todo>, more: bool },
    /// Not a text.
    Other,
}

pub enum Job {
    List,
    View(PathBuf),
    Save { text: String, open: bool },
    /// No `path`: the first list, also one that does not exist yet.
    Add { path: Option<PathBuf>, text: String },
    Tick { path: PathBuf, line: usize, text: String, done: bool },
    NewList { name: String, open: bool },
    Delete(PathBuf),
    /// The page is closed: forget what was read.
    Close,
}

/// What was typed and could not be saved.
#[derive(Debug, PartialEq)]
pub enum Back {
    Note(String),
    Todo(String),
    Name(String),
    Nothing,
}

#[derive(Debug, PartialEq)]
pub enum What {
    List(Vec<Entry>),
    Abouts(Vec<(PathBuf, About)>),
    Body(PathBuf, Body),
    /// A new file; `open` it in the editor.
    Saved { path: PathBuf, open: bool },
    Failed { why: String, back: Back },
}

/// `turn` is the one the job was sent with.
pub struct Reply {
    pub turn: u32,
    pub what: What,
}

enum Msg {
    Job(u32, Job),
    Flush(Sender<()>),
}

/// An experiment: off until it is chosen in the tray menu.
static ON: AtomicBool = AtomicBool::new(false);

pub fn on() -> bool {
    ON.load(Relaxed)
}

/// The panel takes it over at its next layout, at the latest when it opens.
pub fn set_on(on: bool) {
    ON.store(on, Relaxed);
}

static WORKER: OnceLock<Sender<Msg>> = OnceLock::new();

/// Answers come to `ui` as `WM_APP_NOTES`.
pub fn send(ui: HWND, turn: u32, job: Job) {
    let ui = ui.0 as isize;
    let tx = WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        com_thread(move || work(ui, &rx));
        tx
    });
    let _ = tx.send(Msg::Job(turn, job));
}

/// The process ends: waits until everything asked for is on the disk, but not for a disk that hangs.
pub fn flush() {
    if let Some(tx) = WORKER.get() {
        let (done, wait) = mpsc::channel();
        let _ = tx.send(Msg::Flush(done));
        let _ = wait.recv_timeout(Duration::from_secs(2));
    }
}

/// Documents\Notes, whether it exists or not. Does not touch the disk.
pub fn folder() -> io::Result<PathBuf> {
    // SAFETY: plain shell call; the result is freed in pwstr_to_string.
    let p = unsafe { SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DONT_VERIFY, None) }?;
    Ok(PathBuf::from(pwstr_to_string(p)).join("Notes"))
}

fn work(ui: isize, rx: &Receiver<Msg>) {
    let mut turn = 0;
    // Second lines already read, by file and time of change; `rest` are still to be read, between the jobs.
    let mut known: HashMap<PathBuf, (SystemTime, About)> = HashMap::new();
    let mut rest: VecDeque<Entry> = VecDeque::new();
    let mut fresh = Vec::new();
    let mut told = Instant::now();
    let post = |turn, what| drop(post_box(HWND(ui as _), WM_APP_NOTES, Reply { turn, what }));
    loop {
        let msg = if rest.is_empty() { rx.recv().map_err(|_| ()) } else { rx.try_recv().map_err(|_| ()) };
        match msg {
            Ok(Msg::Flush(done)) => drop(done.send(())),
            Ok(Msg::Job(t, Job::Close)) => {
                turn = t;
                (known, rest, fresh) = Default::default();
            }
            Ok(Msg::Job(t, job)) => {
                turn = t;
                for mut what in folder().map_or_else(|e| vec![failed(&e, Back::Nothing)], |dir| run(&dir, job)) {
                    if let What::List(entries) = &mut what {
                        for e in entries.iter_mut().filter(|e| !e.new) {
                            e.about = known.get(&e.path).filter(|k| k.0 == e.time).map(|k| k.1.clone());
                        }
                        (rest, fresh) = (entries.iter().filter(|e| e.about.is_none()).cloned().collect(), Vec::new());
                    }
                    post(turn, what);
                }
            }
            Err(()) => {
                let Some(e) = rest.pop_front() else { return };
                let about = about(&e);
                known.insert(e.path.clone(), (e.time, about.clone()));
                fresh.push((e.path, about));
                if rest.is_empty() || told.elapsed() > Duration::from_millis(50) {
                    post(turn, What::Abouts(std::mem::take(&mut fresh)));
                    told = Instant::now();
                }
            }
        }
    }
}

fn run(dir: &Path, job: Job) -> Vec<What> {
    let listed = || list(dir).map_or_else(|e| failed(&e, Back::Nothing), What::List);
    // A file deleted elsewhere also leaves the list.
    let gone = |e: &io::Error| (e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND.0 as i32)).then(listed);
    // A changed list: its state, also after a failure, for the circle to go back.
    let changed = |path: PathBuf, r: io::Result<()>, back: Back| {
        let mut out: Vec<What> = r.err().map(|e| failed(&e, back)).into_iter().collect();
        match view(&path) {
            Ok(b) => {
                if let Body::Todos { items, .. } = &b {
                    out.push(What::Abouts(vec![(path.clone(), counted(items))]));
                }
                out.push(What::Body(path, b));
            }
            Err(e) => out.extend(gone(&e)),
        }
        out
    };
    match job {
        Job::List => vec![listed()],
        Job::View(path) => match view(&path) {
            Ok(b) => vec![What::Body(path, b)],
            Err(e) => [failed(&e, Back::Nothing)].into_iter().chain(gone(&e)).collect(),
        },
        Job::Save { text, open } => {
            let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or_default();
            match create(dir, &file_name(first, s::NOTE.get()), "txt", text.replace('\n', "\r\n").as_bytes()) {
                Ok(path) => vec![What::Saved { path, open }, listed()],
                Err(e) => vec![failed(&e, Back::Note(text))],
            }
        }
        Job::NewList { name, open } => match create(dir, &file_name(&name, s::TODOS.get()), "todo", b"") {
            Ok(path) => vec![What::Saved { path, open }, listed()],
            Err(e) => vec![failed(&e, Back::Name(name))],
        },
        Job::Add { path, text } => {
            let path = match path.map_or_else(|| list(dir).map(|l| first_list(&l, true).filter(|e| !e.new).map(|e| e.path.clone())), |p| Ok(Some(p))) {
                Ok(p) => p,
                Err(e) => return vec![failed(&e, Back::Todo(text))],
            };
            if let Some(path) = path {
                let r = change(&path, |d| d.add(&text).map(|()| true));
                return changed(path, r, Back::Todo(text));
            }
            let mut d = Doc::new(Vec::new(), false, CP_ACP).unwrap();
            match d.add(&text).and_then(|()| create(dir, s::TODOS.get(), "todo", &d.bytes)) {
                Ok(path) => vec![What::Saved { path, open: false }, listed()],
                Err(e) => vec![failed(&e, Back::Todo(text))],
            }
        }
        Job::Tick { path, line, text, done } => {
            let r = change(&path, |d| Ok(d.tick(line, &text, done)));
            changed(path, r, Back::Nothing)
        }
        Job::Delete(path) => {
            let r = recycle(&path);
            r.err().map(|e| failed(&e, Back::Nothing)).into_iter().chain([listed()]).collect()
        }
        Job::Close => Vec::new(),
    }
}

fn failed(e: &io::Error, back: Back) -> What {
    let code = |c: windows::Win32::Foundation::WIN32_ERROR| e.raw_os_error() == Some(c.0 as i32);
    let why = if code(ERROR_SHARING_VIOLATION) || code(ERROR_LOCK_VIOLATION) {
        s::FILE_BUSY.get().into()
    } else if code(ERROR_DISK_FULL) || code(ERROR_HANDLE_DISK_FULL) {
        s::DISK_FULL.get().into()
    } else {
        match e.kind() {
            ErrorKind::PermissionDenied => s::NO_ACCESS.get().into(),
            ErrorKind::NotFound if code(ERROR_FILE_NOT_FOUND) => s::FILE_GONE.get().into(),
            ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::AlreadyExists => s::NOTES_AWAY.get().into(),
            ErrorKind::InvalidData => s::NOT_IN_ENCODING.get().into(),
            ErrorKind::FileTooLarge => s::LIST_TOO_LONG.get().into(),
            _ => e.to_string(),
        }
    };
    What::Failed { why, back }
}

/// The lists, then the notes, each the last changed first.
fn list(dir: &Path) -> io::Result<Vec<Entry>> {
    let mut found = Vec::new();
    match fs::read_dir(dir) {
        // No folder is fine, a folder on a share that is off is not.
        Err(e) if [ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND].iter().any(|c| e.raw_os_error() == Some(c.0 as i32)) && dir.parent().is_some_and(Path::is_dir) => {}
        Err(e) => return Err(e),
        Ok(entries) => {
            for e in entries.flatten() {
                let (path, Ok(md)) = (e.path(), e.metadata()) else { continue };
                let has = |x: &str| path.extension().is_some_and(|e| e.eq_ignore_ascii_case(x));
                let any = |bits: u32| md.file_attributes() & bits != 0;
                if !md.is_file() || any(FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0) || !has("txt") && !has("todo") {
                    continue;
                }
                found.push(Entry {
                    name: path.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
                    todo: has("todo"),
                    time: md.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                    cloud: any(FILE_ATTRIBUTE_OFFLINE.0 | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0),
                    new: false,
                    about: None,
                    path,
                });
            }
        }
    }
    if !found.iter().any(|e| e.todo) {
        let name = s::TODOS.get();
        found.push(Entry { path: dir.join(name).with_extension("todo"), name: name.into(), todo: true, time: SystemTime::now(), cloud: false, new: true, about: Some(About::Done(0, 0)) });
    }
    found.sort_by_cached_key(|e| (!e.todo, Reverse(e.time), e.name.to_lowercase()));
    Ok(found)
}

/// The list a to-do goes to while none is chosen; one that must be fetched first only if `cloud` and there is no other.
pub fn first_list(entries: &[Entry], cloud: bool) -> Option<&Entry> {
    entries.iter().find(|e| e.todo && !e.cloud).or_else(|| entries.iter().find(|e| e.todo && cloud))
}

fn counted(items: &[Todo]) -> About {
    About::Done(items.iter().filter(|t| t.done).count(), items.len())
}

fn about(e: &Entry) -> About {
    if e.cloud {
        return About::Date;
    }
    match view(&e.path) {
        Ok(Body::Todos { items, more: false }) => counted(&items),
        Ok(Body::Text { text, more: false }) => {
            let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
            match (lines.next(), lines.count()) {
                (None, _) => About::Date,
                (Some(l), 0) => About::Line(l.into()),
                (Some(_), n) => About::More(n + 1),
            }
        }
        _ => About::Date,
    }
}

/// The text without the first line where that is the title.
fn view(path: &Path) -> io::Result<Body> {
    let mut bytes = Vec::new();
    File::open(path)?.take(PART as u64 + 1).read_to_end(&mut bytes)?;
    let more = bytes.len() > PART;
    bytes.truncate(PART);
    let Some(d) = Doc::new(bytes, more, CP_ACP) else { return Ok(Body::Other) };
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("todo")) {
        return Ok(Body::Todos { items: d.todos(), more });
    }
    let lines: Vec<String> = d.lines().into_iter().map(|l| l.1).collect();
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let titled = lines.first().is_some_and(|l| {
        let numbered = |n: &str| n.strip_prefix(" (").and_then(|n| n.strip_suffix(')')).is_some_and(|n| n.parse::<u32>().is_ok());
        let name = file_name(l, "");
        // What a long line lost in the title stays readable.
        !name.is_empty() && l.trim().chars().count() <= NAME_MAX && stem.strip_prefix(&*name).is_some_and(|n| n.is_empty() || numbered(n))
    });
    Ok(Body::Text { text: lines[titled as usize..].join("\n").trim_end().into(), more })
}

/// A file name out of what the user typed: inside the folder, allowed by Windows, never empty.
fn file_name(text: &str, empty: &str) -> String {
    let clean: String = text.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).collect();
    let words = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let edge = |c| c == '.' || c == ' ';
    let name: String = words.trim_matches(edge).chars().take(NAME_MAX).collect();
    let name = name.trim_end_matches(edge);
    let device = name.split('.').next().unwrap_or_default().trim().to_uppercase();
    let port = |p| device.strip_prefix(p).is_some_and(|n: &str| n.chars().count() == 1 && n.chars().all(|c| "0123456789¹²³".contains(c)));
    if name.is_empty() {
        empty.into()
    } else if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&&*device) || port("COM") || port("LPT") {
        format!("_{name}")
    } else {
        name.into()
    }
}

/// Makes a new file, never over an old one: the next free name is taken.
fn create(dir: &Path, name: &str, ext: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    for n in 1.. {
        let path = dir.join(if n == 1 { format!("{name}.{ext}") } else { format!("{name} ({n}).{ext}") });
        match File::create_new(&path) {
            Ok(f) => {
                write(f, &path, bytes)?;
                return Ok(path);
            }
            // Windows refuses access where a folder has the name.
            Err(e) if e.kind() == ErrorKind::AlreadyExists || path.is_dir() => {}
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

/// All of it on the disk, or no file.
fn write(mut f: File, path: &Path, bytes: &[u8]) -> io::Result<()> {
    let r = f.write_all(bytes).and_then(|()| f.sync_all());
    drop(f);
    if r.is_err() {
        let _ = fs::remove_file(path);
    }
    r
}

/// Reads the file anew and, if `edit` says so, exchanges it for the edited one.
fn change(path: &Path, edit: impl FnOnce(&mut Doc) -> io::Result<bool>) -> io::Result<()> {
    let md = fs::metadata(path)?;
    if md.permissions().readonly() {
        return Err(ErrorKind::PermissionDenied.into());
    }
    if md.len() > PART as u64 {
        return Err(ErrorKind::FileTooLarge.into());
    }
    let mut d = Doc::new(fs::read(path)?, false, CP_ACP).ok_or(ErrorKind::InvalidData)?;
    if !edit(&mut d)? {
        return Ok(());
    }
    let dir = path.parent().ok_or(ErrorKind::NotFound)?;
    let beside = create(dir, &path.file_name().unwrap_or_default().to_string_lossy(), "tmp", &d.bytes)?;
    // SAFETY: both strings outlive the call. It keeps the rights and the dates of the old file.
    let swap = || unsafe { ReplaceFileW(PCWSTR(wide(path).as_ptr()), PCWSTR(wide(&beside).as_ptr()), None, REPLACE_FILE_FLAGS(0), None, None) };
    let mut r = swap();
    // Virus scanners and backups hold a changed file for a moment.
    for _ in 0..5 {
        if r.is_err() {
            std::thread::sleep(Duration::from_millis(40));
            r = swap();
        }
    }
    r.or_else(|e| {
        // It can fail with the old file gone already: then the new one is all there is.
        if path.try_exists().is_ok_and(|there| !there) {
            return fs::rename(&beside, path);
        }
        let _ = fs::remove_file(&beside);
        Err(io::Error::from_raw_os_error(e.code().0 & 0xFFFF))
    })
}

/// Into the Recycle Bin; where there is none, Windows asks first.
fn recycle(path: &Path) -> io::Result<()> {
    let mut from = wide(path);
    from.push(0);
    let mut op = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(from.as_ptr()), fFlags: (FOF_ALLOWUNDO | FOF_SILENT | FOF_WANTNUKEWARNING).0 as u16, ..Default::default() };
    // Without FOF_NOCONFIRMATION: with it a file on a share is gone without a question.
    // FOF_SILENT: a progress window would take the focus, and the menu would hide.
    // SAFETY: a list of one path with two zeros at its end, alive during the call. Windows shows its own errors.
    unsafe { SHFileOperationW(&mut op) };
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Enc {
    Utf8,
    Utf16Le,
    Utf16Be,
    Ansi(u32),
}

/// A text file as its bytes, so that a change leaves everything else as it was.
struct Doc {
    bytes: Vec<u8>,
    bom: usize,
    enc: Enc,
}

impl Doc {
    /// None: not a text. `cut`: the end is missing; `ansi`: the code page for what is no Unicode.
    fn new(bytes: Vec<u8>, cut: bool, ansi: u32) -> Option<Doc> {
        let (bom, enc) = match &bytes[..] {
            [0xEF, 0xBB, 0xBF, ..] => (3, Enc::Utf8),
            [0xFF, 0xFE, ..] => (2, Enc::Utf16Le),
            [0xFE, 0xFF, ..] => (2, Enc::Utf16Be),
            b if b.contains(&0) => return None,
            b => match std::str::from_utf8(b) {
                Err(e) if !cut || e.error_len().is_some() => (0, Enc::Ansi(ansi)),
                _ => (0, Enc::Utf8),
            },
        };
        Some(Doc { bytes, bom, enc })
    }

    fn width(&self) -> usize {
        if matches!(self.enc, Enc::Utf16Le | Enc::Utf16Be) { 2 } else { 1 }
    }

    /// The unit at byte `i`.
    fn unit(&self, i: usize) -> u16 {
        match self.enc {
            Enc::Utf16Le => u16::from_le_bytes([self.bytes[i], self.bytes[i + 1]]),
            Enc::Utf16Be => u16::from_be_bytes([self.bytes[i], self.bytes[i + 1]]),
            _ => self.bytes[i] as u16,
        }
    }

    fn decode(&self, from: usize, to: usize) -> String {
        let b = &self.bytes[from..to];
        match self.enc {
            Enc::Utf8 => String::from_utf8_lossy(b).into_owned(),
            Enc::Ansi(cp) => {
                let mut u = vec![0u16; b.len()];
                // SAFETY: both buffers carry their lengths; no code page gives more units than bytes.
                let n = unsafe { MultiByteToWideChar(cp, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), b, Some(&mut u)) };
                String::from_utf16_lossy(&u[..n.max(0) as usize])
            }
            _ => String::from_utf16_lossy(&(from..to.saturating_sub(1)).step_by(2).map(|i| self.unit(i)).collect::<Vec<_>>()),
        }
    }

    /// None: a character that this encoding does not have.
    fn encode(&self, t: &str) -> Option<Vec<u8>> {
        Some(match self.enc {
            Enc::Utf8 => t.into(),
            Enc::Utf16Le => t.encode_utf16().flat_map(u16::to_le_bytes).collect(),
            Enc::Utf16Be => t.encode_utf16().flat_map(u16::to_be_bytes).collect(),
            Enc::Ansi(cp) => {
                let u: Vec<u16> = t.encode_utf16().collect();
                let (mut b, mut lost) = (vec![0u8; u.len() * 4], BOOL(0));
                // SAFETY: both buffers carry their lengths; `lost` outlives the call.
                let n = unsafe { WideCharToMultiByte(cp, WC_NO_BEST_FIT_CHARS, &u, Some(&mut b), PCSTR::null(), Some(&mut lost)) };
                if n <= 0 || lost.as_bool() {
                    return None;
                }
                b.truncate(n as usize);
                b
            }
        })
    }

    /// Each line without its end, and the byte it starts at.
    fn lines(&self) -> Vec<(usize, String)> {
        let (w, mut out, mut start) = (self.width(), Vec::new(), self.bom);
        let end = self.bytes.len() - (self.bytes.len() - self.bom) % w;
        let line = |a, b| (a, self.decode(a, b).trim_end_matches('\r').to_string());
        for i in (self.bom..end).step_by(w) {
            if self.unit(i) == b'\n' as u16 {
                out.push(line(start, i));
                start = i + w;
            }
        }
        if start < end {
            // A long file can be cut inside its last character.
            let (at, last) = line(start, end);
            out.push((at, last.trim_end_matches('\u{FFFD}').into()));
        }
        out
    }

    fn todos(&self) -> Vec<Todo> {
        let todo = |(line, (_, l)): (usize, (usize, String))| {
            let done = match l.get(..2)? {
                "- " => false,
                "+ " => true,
                _ => return None,
            };
            let text = l[2..].trim();
            (!text.is_empty()).then(|| Todo { line, text: text.into(), done })
        };
        self.lines().into_iter().enumerate().filter_map(todo).collect()
    }

    /// Changes the sign of the to-do that was shown as `text` in `line`, wherever it is now. False: nothing to change.
    fn tick(&mut self, line: usize, text: &str, done: bool) -> bool {
        let todos = self.todos();
        let same = |t: &&Todo| t.text == text;
        let Some(t) = todos.iter().filter(same).find(|t| t.line == line).or_else(|| todos.iter().filter(same).find(|t| t.done != done)).filter(|t| t.done != done) else { return false };
        let at = self.lines()[t.line].0 + (self.enc == Enc::Utf16Be) as usize;
        self.bytes[at] = if done { b'+' } else { b'-' };
        true
    }

    /// Each line of `text` as an open to-do at the end, with the line ends the file has.
    fn add(&mut self, text: &str) -> io::Result<()> {
        let w = self.width();
        let units: Vec<u16> = (self.bom..self.bytes.len().saturating_sub(w - 1)).step_by(w).map(|i| self.unit(i)).collect();
        let first = units.iter().position(|&u| u == b'\n' as u16);
        let eol = if first.is_some_and(|i| i == 0 || units[i - 1] != b'\r' as u16) { "\n" } else { "\r\n" };
        let unended = units.last().is_some_and(|&u| u != b'\n' as u16);
        let mut out = String::new();
        for l in text.lines().map(str::trim).map(|l| l.strip_prefix("- ").unwrap_or(l)).filter(|l| !l.is_empty()) {
            out += &if unended { format!("{eol}- {l}") } else { format!("- {l}{eol}") };
        }
        self.bytes.extend(self.encode(&out).ok_or(ErrorKind::InvalidData)?);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn tmp(name: &str) -> Tmp {
        let p = std::env::temp_dir().join(format!("truestart-notes-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }

    fn save(dir: &Path, text: &str) -> PathBuf {
        match run(dir, Job::Save { text: text.into(), open: false }).swap_remove(0) {
            What::Saved { path, .. } => path,
            w => panic!("{w:?}"),
        }
    }

    fn name(p: &Path) -> &str {
        p.file_name().unwrap().to_str().unwrap()
    }

    #[test]
    fn a_change_touches_nothing_else_in_any_encoding() {
        let le = |t: &str| t.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        let be = |t: &str| t.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
        let ansi = |t: &str| Doc { bytes: vec![], bom: 0, enc: Enc::Ansi(1251) }.encode(t).unwrap();
        type Encode<'a> = &'a dyn Fn(&str) -> Vec<u8>;
        let kinds: [(&[u8], Encode); 5] = [(b"", &|t| t.into()), (b"\xEF\xBB\xBF", &|t| t.into()), (b"\xFF\xFE", &le), (b"\xFE\xFF", &be), (b"", &ansi)];
        for (bom, enc) in kinds {
            for eol in ["\r\n", "\n"] {
                for end in [eol, ""] {
                    let file = |t: &str| [bom, &enc(&t.replace('|', eol))].concat();
                    let old = format!("Магазин|- Хлеб|+ Сыр| - нет|- Молоко{}", if end.is_empty() { "" } else { "|" });
                    let mut d = Doc::new(file(&old), false, 1251).unwrap();
                    assert_eq!(d.todos().iter().map(|t| (t.line, &*t.text, t.done)).collect::<Vec<_>>(), [(1, "Хлеб", false), (2, "Сыр", true), (4, "Молоко", false)]);
                    assert!(d.tick(4, "Молоко", true));
                    assert_eq!(d.bytes, file(&old.replace("- М", "+ М")));
                    assert!(d.tick(4, "Молоко", false));
                    d.add("Чай\n\n- Соль").unwrap();
                    assert_eq!(d.bytes, file(&if end.is_empty() { format!("{old}|- Чай|- Соль") } else { format!("{old}- Чай|- Соль|") }));
                }
            }
        }
        let mut d = Doc::new(ansi("- Хлеб"), false, 1251).unwrap();
        assert_eq!(d.add("😀").unwrap_err().kind(), ErrorKind::InvalidData);
        assert_eq!(d.bytes, ansi("- Хлеб"));
    }

    #[test]
    fn a_tick_follows_its_text() {
        let doc = |t: &str| Doc::new(t.into(), false, CP_ACP).unwrap();
        let mut d = doc("- new\n- a\n- b\n");
        assert!(d.tick(0, "a", true), "a line was put above");
        assert_eq!(d.bytes, b"- new\n+ a\n- b\n");
        assert!(!d.tick(0, "gone", true));
        assert!(!d.tick(1, "a", true), "ticked elsewhere already");
        let mut twice = doc("- a\n- a\n");
        assert!(twice.tick(1, "a", true));
        assert_eq!(twice.bytes, b"- a\n+ a\n");
    }

    #[test]
    fn names_that_windows_takes() {
        let long = "я".repeat(300);
        let cut = "я".repeat(NAME_MAX);
        for (text, want) in [("a/b: c?", "a b c"), ("CON", "_CON"), ("com1.x", "_com1.x"), ("Comma", "Comma"), (r"..\x", "x"), (".", "Note"), ("end.", "end"), ("😀 party", "😀 party"), (&long, &cut)] {
            assert_eq!(file_name(text, "Note"), want, "{text}");
        }
    }

    #[test]
    fn a_note_never_replaces_another() {
        let t = tmp("same");
        let dir = t.0.join("Notes");
        let got = [save(&dir, "Trip\nlake"), save(&dir, "TRIP"), save(&dir, "Trip")];
        assert_eq!(got.iter().map(|p| name(p)).collect::<Vec<_>>(), ["Trip.txt", "TRIP (2).txt", "Trip (3).txt"]);
        assert_eq!(fs::read(&got[0]).unwrap(), b"Trip\r\nlake");
        assert_eq!(view(&got[0]).unwrap(), Body::Text { text: "lake".into(), more: false });
        assert_eq!(view(&got[1]).unwrap(), Body::Text { text: String::new(), more: false });
        let ask = save(&dir, "Call: mum?");
        assert_eq!((name(&ask), view(&ask).unwrap()), ("Call mum.txt", Body::Text { text: String::new(), more: false }));
        let long = "x".repeat(NAME_MAX + 1);
        assert_eq!(view(&save(&dir, &long)).unwrap(), Body::Text { text: long, more: false });
        fs::write(&got[2], "Other\ntext").unwrap();
        assert_eq!(view(&got[2]).unwrap(), Body::Text { text: "Other\ntext".into(), more: false }, "only the title is left out");
    }

    #[test]
    fn a_list_is_ticked_and_grows_in_its_file() {
        let t = tmp("list");
        let What::List(first) = run(&t.0.join("Notes"), Job::List).swap_remove(0) else { panic!() };
        assert!(first.len() == 1 && first[0].new && !first[0].path.exists() && !t.0.join("Notes").exists());
        run(&t.0, Job::Add { path: None, text: "milk".into() });
        let path = t.0.join("To-dos.todo");
        run(&t.0, Job::Add { path: None, text: "bread\nsalt".into() });
        fs::write(t.0.join("To-dos.todo.tmp"), "mine").unwrap();
        let after = run(&t.0, Job::Tick { path: path.clone(), line: 1, text: "bread".into(), done: true });
        assert_eq!(after[0], What::Abouts(vec![(path.clone(), About::Done(1, 3))]));
        assert_eq!(fs::read(&path).unwrap(), b"- milk\r\n+ bread\r\n- salt\r\n");
        assert_eq!(fs::read(t.0.join("To-dos.todo.tmp")).unwrap(), b"mine");
        assert_eq!(fs::read_dir(&t.0).unwrap().count(), 2, "nothing is left beside it");
        fs::remove_file(&path).unwrap();
        assert!(matches!(&run(&t.0, Job::View(path.clone()))[..], [What::Failed { .. }, What::List(l)] if l[0].new), "gone from the list too");
    }

    #[test]
    fn what_cannot_be_written_is_left_as_it_was() {
        use std::os::windows::fs::OpenOptionsExt;
        let t = tmp("fail");
        let path = t.0.join("a.todo");
        fs::write(&path, "- x\n").unwrap();
        let add = || run(&t.0, Job::Add { path: Some(path.clone()), text: "y".into() }).swap_remove(0);
        let refused = |why: &str| What::Failed { why: why.into(), back: Back::Todo("y".into()) };
        let mut p = fs::metadata(&path).unwrap().permissions();
        p.set_readonly(true);
        fs::set_permissions(&path, p.clone()).unwrap();
        assert_eq!(add(), refused(s::NO_ACCESS.1));
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(false);
        fs::set_permissions(&path, p).unwrap();
        // Others may read it, not replace it.
        let held = fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
        assert!(matches!(add(), What::Failed { back: Back::Todo(_), .. }));
        let brief = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            drop(held);
        });
        change(&path, |_| Ok(true)).unwrap();
        brief.join().unwrap();
        assert_eq!((fs::read(&path).unwrap(), fs::read_dir(&t.0).unwrap().count()), (b"- x\n".to_vec(), 1));
        // A file in the place of the folder.
        let r = run(&path, Job::Save { text: "z".into(), open: false });
        assert_eq!(r, [What::Failed { why: s::NOTES_AWAY.1.into(), back: Back::Note("z".into()) }]);
    }

    #[test]
    fn long_files_and_programs() {
        let t = tmp("big");
        let file = |n: &str, b: &[u8]| {
            fs::write(t.0.join(n), b).unwrap();
            t.0.join(n)
        };
        let big = file("big.todo", "- ж\n".repeat(30_000).as_bytes());
        assert!(matches!(view(&big).unwrap(), Body::Todos { more: true, .. }));
        assert_eq!(change(&big, |_| Ok(true)).unwrap_err().kind(), ErrorKind::FileTooLarge);
        assert_eq!(view(&file("prog.txt", b"MZ\x90\0\x03\0")).unwrap(), Body::Other);
        file("not one.md", b"x");
        let e = list(&t.0).unwrap();
        assert_eq!(e.iter().map(|e| (&*e.name, e.todo)).collect::<Vec<_>>(), [("big", true), ("prog", false)]);
        let long = file("long.txt", format!("x{}", "я".repeat(PART)).as_bytes());
        assert!(matches!(view(&long).unwrap(), Body::Text { text, more: true } if text.ends_with('я')), "no half character at the end");
    }
}
