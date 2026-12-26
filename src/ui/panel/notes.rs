//! The page of notes: what it holds, what its keys and rows do. The files belong to `crate::notes`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use windows::Win32::Foundation::*;
use windows::Win32::Globalization::GetDateFormatEx;
use windows::Win32::Graphics::DirectWrite::{DWRITE_TEXT_METRICS, IDWriteTextLayout};
use windows::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
use windows::Win32::System::Time::FileTimeToSystemTime;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use super::draw::PAD;
use super::{CARET_TIMER, Panel, SLOW_TIMER};
use crate::notes::{self, About, Back, Body, Entry, Job, Reply, What};
use crate::system::actions;
use crate::ui::layout::{self, Nav, Page, PageLayout, RowKind};
use crate::ui::searchbox::SearchBox;
use crate::ui::strings as s;
use crate::win::message;

/// "Reading notes…" shows only after this long, or it would flicker at each opening.
const SLOW_AFTER_MS: u32 = 300;
/// A line of text (px at 96 DPI), for the wheel and the arrows.
const LINE: f32 = 20.0;

/// Where typed text goes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Field {
    #[default]
    Note,
    Todo,
    /// The name of a new list.
    Name,
}

/// While the page is closed only the two drafts are kept.
#[derive(Default)]
pub(super) struct Notes {
    pub open: bool,
    /// Changes with each opening and closing: answers of an older one are stale.
    turn: u32,
    pub loaded: bool,
    pub slow: bool,
    pub entries: Vec<Entry>,
    pub chosen: Option<PathBuf>,
    /// The list that was chosen last: Tab goes back to it.
    list: Option<PathBuf>,
    pub body: Option<Body>,
    pub text: Option<IDWriteTextLayout>,
    /// To-dos that were done when their list was first shown on this page.
    hidden: HashMap<PathBuf, Vec<String>>,
    pub field: Field,
    note: SearchBox,
    todo: SearchBox,
    name: SearchBox,
    /// A note was saved on this page.
    saved: bool,
    pub err: Option<String>,
    pub err_text: Option<IDWriteTextLayout>,
    /// `hot` was chosen with the keyboard: only then do Enter and Space mean the row.
    pub keys: bool,
    pub at: PageLayout,
}

impl Notes {
    pub fn typed(&mut self) -> &mut SearchBox {
        match self.field {
            Field::Note => &mut self.note,
            Field::Todo => &mut self.todo,
            Field::Name => &mut self.name,
        }
    }

    /// The text of a field, and what stands there while it is empty.
    pub fn shown(&self, f: Field) -> (&SearchBox, &'static str) {
        match f {
            Field::Note => (&self.note, if self.saved { s::ANOTHER_NOTE.get() } else { s::QUICK_NOTE.get() }),
            Field::Todo => (&self.todo, s::ANOTHER_TODO.get()),
            Field::Name => (&self.name, s::NEW_LIST.get()),
        }
    }

    pub fn entry(&self) -> Option<&Entry> {
        self.find(self.chosen.as_ref()).map(|i| &self.entries[i])
    }

    fn find(&self, path: Option<&PathBuf>) -> Option<usize> {
        self.entries.iter().position(|e| Some(&e.path) == path)
    }

    pub fn page(&self) -> Page {
        let lists = self.entries.iter().filter(|e| e.todo).count();
        let (todos, add, text) = match &self.body {
            Some(Body::Todos { items, more }) => (items.len(), !more, 0.0),
            _ => (0, false, 0.0),
        };
        Page { lists, notes: self.entries.len() - lists, naming: self.field == Field::Name, loaded: self.loaded, chosen: self.entry().is_some(), todos, add, text, error: 0.0 }
    }
}

/// The second line of a list or note.
pub(super) fn about(e: &Entry) -> String {
    match &e.about {
        None => String::new(),
        Some(About::Done(_, 0)) => s::EMPTY_LIST.get().into(),
        Some(About::Done(done, all)) if done == all => s::ALL_DONE.get().into(),
        Some(About::Done(done, all)) => s::done_of(*done, *all),
        Some(About::Line(l)) => l.clone(),
        Some(About::More(n)) => s::more_lines(*n),
        Some(About::Date) => when(e.time, SystemTime::now()),
    }
}

fn when(t: SystemTime, now: SystemTime) -> String {
    const DAY: u64 = 86_400 * 10_000_000;
    // 100 ns since 1601 on the clock of the user.
    let local = |t: SystemTime| {
        let unix = t.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
        let n = (unix + Duration::from_secs(11_644_473_600)).as_nanos() as u64 / 100;
        let (utc, mut here) = (FILETIME { dwLowDateTime: n as u32, dwHighDateTime: (n >> 32) as u32 }, FILETIME::default());
        // SAFETY: both live through the call.
        let _ = unsafe { FileTimeToLocalFileTime(&utc, &mut here) };
        ((here.dwHighDateTime as u64) << 32 | here.dwLowDateTime as u64, here)
    };
    if now.duration_since(t).is_ok_and(|d| d.as_secs() < 60) {
        return s::JUST_NOW.get().into();
    }
    let ((then, ft), (now, now_ft)) = (local(t), local(now));
    if then / DAY == now / DAY {
        let min = then % DAY / 600_000_000;
        return format!("{:02}:{:02}", min / 60, min % 60);
    }
    if then / DAY + 1 == now / DAY {
        return s::YESTERDAY.get().into();
    }
    let (mut day, mut today, mut buf) = (SYSTEMTIME::default(), SYSTEMTIME::default(), [0u16; 40]);
    // SAFETY: valid structs, constant strings and a buffer whose length goes along.
    let n = unsafe {
        let _ = (FileTimeToSystemTime(&ft, &mut day), FileTimeToSystemTime(&now_ft, &mut today));
        let form = if day.wYear == today.wYear { w!("d MMM") } else { w!("d MMM yyyy") };
        GetDateFormatEx(if s::russian() { w!("ru-RU") } else { w!("en-US") }, Default::default(), Some(&day), form, Some(&mut buf), PCWSTR::null())
    };
    String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
}

impl Panel {
    fn ask(&self, job: Job) {
        notes::send(self.hwnd, self.notes.turn, job);
    }

    /// Tab and the button in the corner. What was typed into the search stays there.
    pub(super) fn turn_page(&mut self) {
        if self.notes.open {
            self.leave_page();
            // SAFETY: a timer on our own window.
            let _ = unsafe { KillTimer(Some(self.hwnd), CARET_TIMER) };
            self.caret = None;
            self.hot = self.searching().then_some(1);
        } else {
            self.notes.open = true;
            self.notes.turn += 1;
            self.hot = None;
            self.ask(Job::List);
            // SAFETY: a timer on our own window.
            unsafe { SetTimer(Some(self.hwnd), SLOW_TIMER, SLOW_AFTER_MS, None) };
        }
        self.tip = false;
        self.relayout();
        if self.notes.open {
            self.show_caret();
        } else {
            self.paint();
        }
        self.announce();
    }

    pub(super) fn leave_page(&mut self) {
        if self.notes.open {
            let n = std::mem::take(&mut self.notes);
            self.notes = Notes { turn: n.turn + 1, note: n.note, todo: n.todo, ..Default::default() };
            self.ask(Job::Close);
        }
    }

    /// The rows of the page in the place of the two columns; `w` and `h` are those of the menu.
    pub(super) fn lay_out_page(&mut self, w: f32, h: f32) {
        let sc = self.scale();
        let at = |p: &Page, scroll| layout::page_layout(p, sc, w, h, &self.rows, scroll);
        let mut p = self.notes.page();
        match &self.notes.body {
            Some(Body::Text { text, more }) => {
                if self.notes.text.is_none() {
                    let end = if *more { format!("\n\n{}", s::MORE_IN_EDITOR.get()) } else { String::new() };
                    let wide = at(&p, [0.0; 2]).sheet.w - 2.0 * PAD * sc;
                    self.notes.text = self.fonts.wrapped(&self.dw, &format!("{text}{end}"), false, wide);
                }
                p.text = height(&self.notes.text);
            }
            Some(Body::Todos { more: true, .. }) => p.text = 2.0 * LINE * sc,
            _ => {}
        }
        self.notes.err_text = self.notes.err.as_ref().and_then(|e| self.fonts.wrapped(&self.dw, e, true, at(&p, [0.0; 2]).error.w - 2.0 * PAD * sc));
        p.error = height(&self.notes.err_text);
        let mut l = at(&p, self.notes.at.scroll);
        self.rows = std::mem::take(&mut l.rows);
        self.notes.at = l;
    }

    /// The row under a point: what is scrolled out of its band, or lies under an error, is not there.
    pub(super) fn over(&self, x: f32, y: f32) -> Option<usize> {
        let at = &self.notes.at;
        if self.notes.open && self.notes.err.is_some() && at.error.holds(x, y) {
            return None;
        }
        layout::hit(&self.rows, x, y, self.notes.open.then_some(&at.bands))
    }

    /// New rows; the selected one stays selected.
    fn page_changed(&mut self) {
        let kind = self.hot.map(|i| self.rows[i].kind);
        self.relayout();
        self.hot = kind.and_then(|k| self.rows.iter().position(|r| r.kind == k));
        self.notes.keys &= self.hot.is_some();
        self.paint();
    }

    /// Scrolls until row `kind` is seen in full.
    fn reveal(&mut self, kind: RowKind) {
        if let Some(b) = layout::band(kind)
            && let Some(r) = self.rows.iter().find(|r| r.kind == kind)
        {
            let area = self.notes.at.bands[b];
            let (above, below) = ((area.y - r.y).max(0.0), (r.y + r.h - area.y - area.h).max(0.0));
            // The first list brings its caption along.
            let by = if kind == RowKind::Note(0) { -1e9 } else if above > 0.0 { -above } else { below };
            if by != 0.0 {
                self.notes.at.scroll[b] += by;
                self.page_changed();
            }
        }
    }

    fn scroll(&mut self, b: usize, by: f32) {
        self.notes.at.scroll[b] += by;
        self.page_changed();
    }

    pub(super) fn wheel(&mut self, x: f32, turned: f32) {
        let mut lines = 3u32;
        // SAFETY: the setting is one number.
        let _ = unsafe { SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some(&mut lines as *mut u32 as _), Default::default()) };
        let b = (x >= self.notes.at.sheet.x) as usize;
        let step = if lines > 100 { self.notes.at.bands[b].h } else { lines as f32 * LINE * self.scale() };
        self.scroll(b, -turned * step);
        self.notes.keys = false;
    }

    fn choose(&mut self, i: usize) {
        let e = &self.notes.entries[i];
        self.notes.chosen = Some(e.path.clone());
        self.notes.at.scroll[1] = 0.0;
        if e.todo {
            self.notes.list = Some(e.path.clone());
        } else if self.notes.field == Field::Todo {
            self.notes.field = Field::Note;
        }
        self.view();
    }

    /// Asks for the contents of the chosen file.
    fn view(&mut self) {
        (self.notes.body, self.notes.text) = (None, None);
        match self.notes.entry() {
            Some(e) if e.new => self.notes.body = Some(Body::Todos { items: Vec::new(), more: false }),
            Some(e) => self.ask(Job::View(e.path.clone())),
            None => {}
        }
    }

    /// The user went on. Without the files the error stays: there is nothing else to show.
    fn forget_error(&mut self) {
        if self.notes.loaded && self.notes.err.take().is_some() {
            self.page_changed();
        }
    }

    /// From one field to the other.
    fn next_field(&mut self) {
        self.forget_error();
        self.notes.keys = false;
        self.hot = None;
        if self.notes.field != Field::Note {
            self.notes.field = Field::Note;
        } else {
            self.notes.field = Field::Todo;
            let list = self.notes.find(self.notes.list.as_ref()).or_else(|| self.notes.entries.iter().position(|e| e.todo));
            if let Some(i) = list.filter(|&i| Some(&self.notes.entries[i].path) != self.notes.chosen.as_ref()) {
                self.choose(i);
            }
            self.notes.at.scroll[1] = f32::MAX;
        }
        self.caret = Some(true);
        self.page_changed();
        self.announce();
    }

    /// Enter in a field. It is empty at once, so a second Enter finds nothing; a failure brings the text back.
    fn save(&mut self, open: bool) {
        let field = self.notes.field;
        if self.notes.typed().text().trim().is_empty() {
            return;
        }
        let list = self.notes.entry().filter(|e| e.todo && !e.new).map(|e| e.path.clone());
        let text = self.notes.typed().take();
        self.notes.err = None;
        self.ask(match field {
            Field::Note => Job::Save { text, open },
            Field::Name => Job::NewList { name: text, open: false },
            Field::Todo => Job::Add { path: list, text },
        });
        self.page_changed();
    }

    pub(super) fn page_char(&mut self, u: u16, pasted: Option<String>) {
        if u == b' ' as u16
            && self.notes.keys
            && let Some(i) = self.hot
        {
            return self.activate(i);
        }
        let one_line = self.notes.field == Field::Name;
        let field = self.notes.typed();
        let changed = match pasted {
            Some(t) if one_line => field.paste(&t),
            Some(t) => field.paste_lines(&t),
            None => field.on_utf16(u),
        };
        if changed {
            if std::mem::take(&mut self.notes.keys) {
                self.hot = None;
            }
            self.forget_error();
            self.caret = Some(true);
            if self.notes.field == Field::Todo {
                self.reveal(RowKind::AddTodo);
            }
            self.paint();
        }
    }

    /// False: not a key of the page.
    pub(super) fn page_key(&mut self, key: VIRTUAL_KEY, repeat: bool) -> bool {
        // SAFETY: plain query.
        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        let row = self.hot.filter(|_| self.notes.keys);
        match key {
            VK_ESCAPE => self.hide(),
            VK_TAB if shift => self.turn_page(),
            VK_TAB => self.next_field(),
            VK_RETURN => match row {
                Some(i) => self.activate(i),
                None => self.save(shift),
            },
            VK_DELETE => {
                // The next note takes the place of the deleted one: a held key would empty the page.
                if !repeat
                    && let Some(RowKind::Note(n)) = row.map(|i| self.rows[i].kind) {
                    self.delete(n);
                }
            }
            VK_UP => self.step(Nav::Up),
            VK_DOWN => self.step(Nav::Down),
            VK_LEFT => self.step(Nav::Left),
            VK_RIGHT => self.step(Nav::Right),
            VK_PRIOR | VK_NEXT => self.leaf(key == VK_NEXT),
            _ => return false,
        }
        true
    }

    /// The row the keyboard stands on: the chosen one, or the field that is typed into.
    fn stand(&self) -> usize {
        let field = match self.notes.field {
            Field::Note => RowKind::Search,
            Field::Todo => RowKind::AddTodo,
            Field::Name => RowKind::ListName,
        };
        self.hot.filter(|_| self.notes.keys).or_else(|| self.rows.iter().position(|r| r.kind == field)).unwrap_or(0)
    }

    fn step(&mut self, nav: Nav) {
        let from = self.stand();
        // Under the button for the editor lies the text: the arrows move it.
        if self.rows[from].kind == RowKind::OpenNote && matches!(self.notes.body, Some(Body::Text { .. })) {
            let (at, max) = (self.notes.at.scroll[1], self.notes.at.max[1]);
            if nav == Nav::Down && at < max || nav == Nav::Up && at > 0.0 {
                return self.scroll(1, if nav == Nav::Down { 1.0 } else { -1.0 } * LINE * self.scale());
            }
        }
        self.stand_on(layout::navigate(&self.rows, from, nav));
    }

    /// PgUp and PgDn: a text moves by its height, a list by as many rows.
    fn leaf(&mut self, down: bool) {
        let from = self.stand();
        let text = matches!(self.notes.body, Some(Body::Text { .. }));
        // From the field of the note: what is chosen on the right, if it is longer than the sheet.
        let kind = self.rows[from].kind;
        let b = layout::band(kind).unwrap_or((kind != RowKind::NotesFolder && (kind == RowKind::OpenNote || self.notes.at.max[1] > 0.0)) as usize);
        if text && (b == 1 || !self.notes.keys && self.notes.at.max[1] > 0.0) {
            return self.scroll(1, if down { 1.0 } else { -1.0 } * (self.notes.at.bands[1].h - LINE * self.scale()));
        }
        let rows: Vec<usize> = (0..self.rows.len()).filter(|&i| layout::band(self.rows[i].kind) == Some(b)).collect();
        let Some(&first) = rows.first() else { return };
        let n = (self.notes.at.bands[b].h / self.rows[*rows.last().unwrap_or(&first)].h) as usize;
        // The button for the folder stands below the last row.
        let now = rows.iter().position(|&i| i == from).unwrap_or(if kind == RowKind::NotesFolder { rows.len() - 1 } else { 0 });
        self.stand_on(rows[if down { (now + n).min(rows.len() - 1) } else { now.saturating_sub(n) }]);
    }

    /// The keyboard goes to a row; on a field it is where one types.
    fn stand_on(&mut self, i: usize) {
        let kind = self.rows[i].kind;
        let field = match kind {
            RowKind::Search => Some(Field::Note),
            RowKind::AddTodo => Some(Field::Todo),
            RowKind::ListName => Some(Field::Name),
            _ => None,
        };
        self.notes.keys = field.is_none();
        self.hot = self.notes.keys.then_some(i);
        if let Some(f) = field {
            self.notes.field = f;
            self.caret = Some(true);
        }
        self.forget_error();
        self.reveal(kind);
        self.paint();
        self.announce();
    }

    fn delete(&mut self, n: usize) {
        let e = &self.notes.entries[n];
        if !e.new {
            self.ask(Job::Delete(e.path.clone()));
        }
    }

    /// Right click or the menu key on a list or note.
    pub(super) fn note_menu(&mut self, n: usize, at: POINT) {
        if !self.notes.entries[n].new && self.popup(&[(s::DELETE.get(), "\u{E74D}", true)], TPM_LEFTALIGN, at).is_some() {
            self.delete(n);
        }
    }

    fn open_note(&mut self, path: PathBuf) {
        let editor = self.model.editor.as_ref().map(|h| h.launch.clone());
        self.explorer("open note", None, move || match editor {
            // Windows knows no program for this ending; the one for .txt gets the file by name.
            Some(l) if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("todo")) => actions::open_with(&l, &path),
            _ => actions::open_path(&path),
        });
    }

    /// A click, or Enter and Space from the keyboard, on a row of the page.
    pub(super) fn page_row(&mut self, kind: RowKind) {
        self.notes.err = None;
        if self.notes.field == Field::Name && kind != RowKind::ListName {
            self.notes.field = Field::Note;
        }
        match kind {
            RowKind::Search => self.notes.field = Field::Note,
            RowKind::AddTodo => self.notes.field = Field::Todo,
            RowKind::NewList => {
                self.notes.name.clear();
                self.notes.field = Field::Name;
                self.notes.at.scroll[0] = 0.0;
                self.hot = None;
                self.notes.keys = false;
            }
            RowKind::Note(n) => self.choose(n),
            RowKind::Todo(n) => {
                if let (Some(Body::Todos { items, more: false }), Some(path)) = (&self.notes.body, &self.notes.chosen) {
                    let t = &items[n];
                    self.ask(Job::Tick { path: path.clone(), line: t.line, text: t.text.clone(), done: !t.done });
                }
            }
            RowKind::OpenNote => match self.notes.entry() {
                Some(e) if e.new => self.ask(Job::NewList { name: e.name.clone(), open: true }),
                Some(e) => return self.open_note(e.path.clone()),
                None => {}
            },
            RowKind::NotesFolder => {
                return self.explorer("open notes", None, || {
                    let dir = notes::folder()?;
                    std::fs::create_dir_all(&dir)?;
                    actions::open_path(&dir)
                });
            }
            _ => {}
        }
        self.caret = Some(true);
        self.page_changed();
        self.announce();
    }

    /// The files took long to answer.
    pub(super) fn notes_slow(&mut self) {
        self.notes.slow = self.notes.open && !self.notes.loaded && self.notes.err.is_none();
        if self.notes.slow {
            self.paint();
        }
    }

    /// An answer of the worker, also one that comes after the page was closed.
    pub fn on_notes(&mut self, r: Reply) {
        let now = r.turn == self.notes.turn && self.notes.open && self.visible;
        match r.what {
            What::Failed { why, back } => {
                let retry = back != Back::Nothing;
                match back {
                    Back::Note(t) => self.notes.note.put_back(&t),
                    Back::Todo(t) => self.notes.todo.put_back(&t),
                    Back::Name(t) if now => {
                        self.notes.name.put_back(&t);
                        self.notes.field = Field::Name;
                    }
                    _ => {}
                }
                let text = s::note_failed(&why, retry, notes::on());
                if now {
                    self.say(&text);
                    (self.notes.slow, self.notes.err) = (false, Some(text));
                    self.page_changed();
                } else if retry {
                    // Nobody would see that the text is not saved. On its own thread: the box must not hold the panel.
                    std::thread::spawn(move || message(&text));
                }
            }
            What::Saved { path, open: true } => self.open_note(path),
            _ if !now => {}
            What::Saved { path, .. } => {
                if is_list(&path) {
                    self.notes.list = Some(path.clone());
                    self.notes.field = Field::Todo;
                } else {
                    self.notes.saved = true;
                }
                // Whoever has gone on to the to-dos meanwhile stays there.
                if is_list(&path) || self.notes.field == Field::Note {
                    self.notes.chosen = Some(path);
                }
            }
            What::List(entries) => {
                let first = !self.notes.loaded;
                self.notes.entries = entries;
                (self.notes.loaded, self.notes.slow) = (true, false);
                if self.notes.find(self.notes.chosen.as_ref()).is_none() {
                    let i = self.notes.find(self.notes.list.as_ref()).map(|i| &self.notes.entries[i]);
                    let i = i.or_else(|| notes::first_list(&self.notes.entries, self.notes.field == Field::Todo));
                    self.notes.chosen = i.map(|e| e.path.clone());
                }
                if self.notes.entry().is_some_and(|e| e.todo) {
                    self.notes.list = self.notes.chosen.clone();
                }
                self.view();
                self.page_changed();
                if let Some(i) = self.notes.find(self.notes.chosen.as_ref()).filter(|_| !first) {
                    self.reveal(RowKind::Note(i));
                }
            }
            What::Abouts(found) => {
                for (path, about) in found {
                    if let Some(e) = self.notes.entries.iter_mut().find(|e| e.path == path) {
                        e.about = Some(about);
                    }
                }
                self.paint();
            }
            What::Body(path, mut body) if Some(&path) == self.notes.chosen.as_ref() => {
                if let Body::Todos { items, more } = &mut body {
                    let done = || items.iter().filter(|t| t.done).map(|t| t.text.clone()).collect();
                    let mut hidden = self.notes.hidden.entry(path).or_insert_with(done).clone();
                    items.retain(|t| {
                        let i = hidden.iter().position(|h| t.done && *h == t.text);
                        i.map(|i| hidden.swap_remove(i)).is_none()
                    });
                    if self.notes.field == Field::Todo {
                        self.notes.at.scroll[1] = f32::MAX;
                        if *more {
                            self.notes.field = Field::Note;
                        }
                    }
                } else if self.notes.field == Field::Todo {
                    self.notes.field = Field::Note;
                }
                (self.notes.body, self.notes.text) = (Some(body), None);
                self.page_changed();
                if self.notes.keys {
                    self.announce();
                }
            }
            What::Body(..) => {}
        }
    }
}

fn height(t: &Option<IDWriteTextLayout>) -> f32 {
    let mut m = DWRITE_TEXT_METRICS::default();
    // SAFETY: a valid out pointer.
    let _ = t.as_ref().map(|t| unsafe { t.GetMetrics(&mut m) });
    m.height
}

fn is_list(path: &Path) -> bool {
    path.extension().is_some_and(|x| x.eq_ignore_ascii_case("todo"))
}
