//! The look "Aquarium": a sheet of frosted glass filled with water, one capsule of oil that glides over the menu, and lists that come as a
//! drop. One window over everything shows it and lets the pointer through; a thread of its own draws it and sleeps when nothing moves.
//! Pointer and keys belong to the invisible windows under it, whose owner says here what is lit.
//!
//! All places are px of the screen. Inside, lengths are "drawing units": `UNIT` of them are one px at 100 %.

mod gpu;
mod ink;
mod live;
mod motion;
mod state;
mod tone;
mod view;

use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::time::{Duration, Instant};

use windows::Foundation::TypedEventHandler;
use windows::UI::ViewManagement::UISettings;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmFlush};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect};
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::System::DispatcherQueueController;
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use self::live::Stage;
pub use self::motion::Side;
use self::view::View;
use super::panel::dwm_set;

/// Drawing units in a px at 100 %.
const UNIT: f32 = 1.15;

/// A square picture, premultiplied BGRA from the top row down.
#[derive(Debug, PartialEq)]
pub struct Icon {
    pub size: u32,
    pub px: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Sign {
    None,
    Icon(Arc<Icon>),
    /// A sign of "Segoe Fluent Icons" and its colour, sRGB 0 to 1.
    Glyph(char, [f32; 3]),
    /// A sign of the menu itself, and its colour.
    Drawn(Drawn, [f32; 3]),
}

/// The signs of the menu itself. `Up` and `Down`: arrows with a shaft, "one place up".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawn {
    All,
    Lock,
    Sleep,
    Power,
    Restart,
    SignOut,
    NewWindow,
    Location,
    Admin,
    Pin,
    Unpin,
    Up,
    Down,
}

/// What stands at the right end of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    None,
    Right,
    Up,
    Check,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// It can be lit. The capsule passes by all the others.
    Ready,
    /// A command that cannot be used now.
    Off,
    /// Only words, such as "(empty)".
    Words,
    /// A line across; the rest of the row is not looked at.
    Separator,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// What answers the pointer; the capsule covers exactly this.
    pub place: RECT,
    pub kind: Kind,
    pub sign: Sign,
    /// px. 0: the words begin at once. A row without words has its sign in the middle.
    pub sign_size: i32,
    /// px at both ends, and between sign and words.
    pub pad: i32,
    pub gap: i32,
    pub text: String,
    pub second: String,
    /// Small words at the right end.
    pub note: String,
    pub end: End,
    /// Its list is open: the arrow has the colour of the row.
    pub open: bool,
    /// The colour of the liquid, sRGB 0 to 1. None: a pale blue.
    pub hue: Option<[f32; 3]>,
}

/// A raised sheet on the panel.
#[derive(Clone, Debug, PartialEq)]
pub struct Plate {
    pub place: RECT,
    /// px at 100 %.
    pub corner: f32,
    /// The search field, and whether it has the keyboard.
    pub field: bool,
    pub focus: bool,
}

impl Plate {
    /// The corners of the panel, of a plate, and of the search field and the picture of the user; px at 100 %.
    pub const PANEL: f32 = 22.0;
    pub const LARGE: f32 = 16.0;
    pub const SMALL: f32 = 12.0;
    /// The corner of a list.
    pub const LIST: f32 = motion::CORNER / UNIT;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Words {
    pub place: RECT,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Search {
    /// Where the text stands, inside its plate.
    pub place: RECT,
    /// What has been typed, or what may be typed: then `hint`.
    pub text: String,
    pub hint: bool,
    /// Shown right now, after the text.
    pub caret: bool,
    /// What has been typed is selected.
    pub selected: bool,
}

/// Where the first program can be dropped: a dashed frame with small words.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub place: RECT,
    pub text: String,
    /// Letting go now would pin the program.
    pub bright: bool,
}

/// The panel, or a menu that stands alone: then only its rows, on a sheet at `place`.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub place: RECT,
    /// 1.0 at 96 dpi.
    pub scale: f32,
    /// The size of its words, as `List::text`.
    pub text: f32,
    pub title: Words,
    pub avatar: Option<(RECT, Arc<Icon>)>,
    /// At most 12.
    pub plates: Vec<Plate>,
    pub rows: Vec<Row>,
    pub captions: Vec<Words>,
    pub rules: Vec<RECT>,
    pub search: Option<Search>,
    /// The row that is lit is being dragged: the capsule lifts it and is always at its `place`.
    pub held: bool,
    pub zone: Option<Zone>,
}

/// Where a list grows from.
#[derive(Clone, Debug, PartialEq)]
pub struct From {
    /// On the edge of the plate it leaves, at the row.
    pub point: POINT,
    /// Where the list lies from there.
    pub side: Side,
    /// The plate, the panel (`Plate::PANEL`) or the list (`Plate::LIST`) it leaves.
    pub plate: Plate,
}

#[derive(Clone, Debug, PartialEq)]
pub struct List {
    pub id: u64,
    pub place: RECT,
    /// The size of its words: 1.0 at 96 dpi and the ordinary text size of Windows.
    pub text: f32,
    pub rows: Vec<Row>,
    /// None: it is there at once and goes at once.
    pub from: Option<From>,
}

/// What Enter would start: a row of the panel, or a line of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lit {
    Row(usize),
    Line(u64, usize),
}

enum Command {
    Open { scene: Scene, area: RECT, moving: bool, turn: u32, reply: SyncSender<Result<()>> },
    Update(Scene),
    List(List),
    Unlist(u64),
    Lit(Option<Lit>),
    Pointer(Option<POINT>),
    Press(bool),
    Raise,
    Close,
    /// Everything could not be made: once more.
    Retry,
    /// Transparency has been turned on or off in Windows.
    Transparency,
    Quit,
}

/// Every call that makes something goes through here, so that a test can let each of them fail.
fn attempt<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    #[cfg(test)]
    fault::next()?;
    f()
}

/// The same for a call that writes what it has made to a pointer.
fn made<T>(f: impl FnOnce(&mut Option<T>) -> Result<()>) -> Result<T> {
    let mut v = None;
    attempt(|| f(&mut v))?;
    v.ok_or_else(|| E_POINTER.into())
}

/// The drawing thread as the UI thread sees it.
pub struct Glass {
    to: Sender<Command>,
    wake: HANDLE,
    /// Which opening is wanted. The thread shows no other one: `close` counts it up, and so does `claim`.
    turn: Arc<AtomicU32>,
    /// S_OK: ready. S_FALSE: it is being made, and will be soon. `AGAIN`. An error: that is why it could not be made.
    ready: Arc<AtomicI32>,
    /// How long the next opening waits.
    patience: Cell<Duration>,
    /// The window, 0 while there is none.
    hwnd: Arc<AtomicUsize>,
    /// Ends when the thread has let everything go.
    ended: Receiver<()>,
}

/// It has failed or was too late: nobody waits for it until the thread says S_OK. No error, or `ready` would ask it to try once more.
const AGAIN: HRESULT = HRESULT(2);

/// What is only late is waited for: making the glass and the opening together. After an opening in vain the next ones wait `HURRY`, until one
/// was in time: a driver that hangs holds one opening and no other.
const PATIENCE: Duration = Duration::from_secs(1);
const HURRY: Duration = Duration::from_millis(100);
/// The time is up while the glass is being shown: so much longer, or both looks would be seen.
const SHOWING: Duration = Duration::from_millis(50);

/// An opening is shown or given up, never both: true for the one who asks first.
fn claim(turn: &AtomicU32, opening: u32) -> bool {
    turn.compare_exchange(opening, opening.wrapping_add(1), Ordering::SeqCst, Ordering::SeqCst).is_ok()
}

// SAFETY: an event, channels, counters and a value of its owner, who alone calls it. It can be let go beside the menu.
unsafe impl Send for Glass {}

impl Glass {
    /// Returns at once. Window and device are made on the drawing thread, and one opening is drawn that nobody sees, or the first real one
    /// would be slow. `open` waits for that, but fails at once where there is no graphics card. If the device is lost while the menu is open, the
    /// glass hides itself and posts `lost` to `owner`.
    pub fn new(owner: HWND, lost: u32) -> Result<Glass> {
        // SAFETY: an event of ours, closed in `drop` once the thread has ended.
        let wake = unsafe { attempt(|| CreateEventW(None, false, false, None))? };
        let ((to, commands), (end, ended)) = (channel(), channel());
        let glass = Glass { to, wake, turn: Arc::default(), ready: Arc::new(AtomicI32::new(S_FALSE.0)), patience: Cell::new(PATIENCE), hwnd: Arc::default(), ended };
        let (ready, hwnd, again, wanted) = (glass.ready.clone(), glass.hwnd.clone(), glass.to.clone(), glass.turn.clone());
        let handles = (owner.0 as usize, wake.0 as usize);
        #[cfg(test)]
        let fault = fault::LEFT.with_borrow(Arc::clone);
        std::thread::spawn(move || {
            let _end = end;
            // SAFETY: a counter. Not `win::com_thread`: the factories of Windows classes are kept for the whole program, and those from an
            // apartment that has ended with its thread are dead. This one stays, so a second drawing thread can be made.
            let _ = unsafe { CoIncrementMTAUsage() };
            #[cfg(test)]
            fault::LEFT.set(fault);
            let (owner, wake, mut queue) = (HWND(handles.0 as _), HANDLE(handles.1 as _), None);
            loop {
                match Pane::new(&mut queue, &wanted, wake, &again) {
                    Ok(mut pane) => {
                        hwnd.store(pane.window.0.0 as usize, Ordering::SeqCst);
                        ready.store(S_OK.0, Ordering::SeqCst);
                        let Some(open) = pane.run(&commands, &ready) else { return };
                        // The device is gone. Who waits for an answer hears at once that there is none: his command is thrown away below.
                        let _ = cloak(pane.window.0, true);
                        ready.store(S_FALSE.0, Ordering::SeqCst);
                        hwnd.store(0, Ordering::SeqCst);
                        if open {
                            // SAFETY: a message to the window that asked for it.
                            let _ = unsafe { PostMessageW(Some(owner), lost, WPARAM(0), LPARAM(0)) };
                        }
                        while let Ok(c) = commands.try_recv() {
                            if matches!(c, Command::Quit) {
                                return;
                            }
                        }
                    }
                    Err(e) => {
                        ready.store(e.code().0.min(-1), Ordering::SeqCst);
                        loop {
                            match commands.recv() {
                                Ok(Command::Retry) => break,
                                Ok(Command::Quit) | Err(_) => return,
                                Ok(_) => {}
                            }
                        }
                    }
                }
            }
        });
        Ok(glass)
    }

    fn window(&self) -> HWND {
        HWND(self.hwnd.load(Ordering::SeqCst) as _)
    }

    fn send(&self, c: Command) {
        let _ = self.to.send(c);
        // SAFETY: our own event.
        let _ = unsafe { SetEvent(self.wake) };
    }

    /// Whether `open` would try, also while the glass is being made. If it could not be made, this lets it try again for the next time.
    pub fn ready(&self) -> bool {
        let ready = HRESULT(self.ready.load(Ordering::SeqCst));
        if ready.is_err() {
            self.ask_again();
        }
        ready == S_OK || ready == S_FALSE
    }

    fn ask_again(&self) {
        self.ready.store(AGAIN.0, Ordering::SeqCst);
        self.send(Command::Retry);
    }

    /// Returns when the first frame is on the screen; after an error nothing is, and the caller shows another look. What is only late is
    /// waited for, up to `PATIENCE`; an error comes at once, also where the glass is not `ready`. `area`: the part of the screen that may be
    /// drawn on, the work area. The screen is copied while `meanwhile` runs here: it takes the foreground, and must not show anything.
    /// `moving` false: everything is at its goal at once.
    pub fn open(&self, scene: Scene, area: RECT, moving: bool, meanwhile: impl FnOnce()) -> Result<()> {
        let end = Instant::now() + self.patience.get();
        if !self.ready() {
            return Err(ERROR_NOT_READY.into());
        }
        let (reply, shown) = sync_channel(1);
        let turn = self.turn.fetch_add(1, Ordering::SeqCst) + 1;
        self.send(Command::Open { scene, area, moving, turn, reply });
        meanwhile();
        let mut r = shown.recv_timeout(end.saturating_duration_since(Instant::now()));
        if matches!(r, Err(RecvTimeoutError::Timeout)) && !claim(&self.turn, turn) {
            r = shown.recv_timeout(SHOWING);
        }
        let r = match r {
            Ok(r) => r,
            // The thread says itself when it goes on.
            Err(RecvTimeoutError::Timeout) => {
                self.patience.set(HURRY);
                self.ask_again();
                Err(E_FAIL.into())
            }
            // It has thrown the opening away, or is gone.
            Err(RecvTimeoutError::Disconnected) => Err(E_FAIL.into()),
        };
        if r.is_ok() {
            self.patience.set(PATIENCE);
        } else {
            self.close();
        }
        r
    }

    /// The panel has changed. The scale stays as it was when it opened.
    pub fn update(&self, scene: Scene) {
        self.send(Command::Update(scene));
    }

    /// Opens a list, or puts another in the place of the one with this id. The newest lies on top.
    pub fn list(&self, list: List) {
        self.send(Command::List(list));
    }

    pub fn unlist(&self, id: u64) {
        self.send(Command::Unlist(id));
    }

    pub fn lit(&self, to: Option<Lit>) {
        self.send(Command::Lit(to));
    }

    /// None: the pointer is elsewhere, or the keyboard chooses; the light then stands at the icon.
    pub fn pointer(&self, at: Option<POINT>) {
        self.send(Command::Pointer(at));
    }

    pub fn press(&self, down: bool) {
        self.send(Command::Press(down));
    }

    /// Above every other window again: after an opening, which leaves the order of the windows as it is, and after a menu of Windows.
    pub fn raise(&self) {
        self.send(Command::Raise);
    }

    /// Everything goes at once, in one frame of the screen.
    pub fn close(&self) {
        self.turn.fetch_add(1, Ordering::SeqCst);
        let _ = cloak(self.window(), true);
        self.send(Command::Close);
    }
}

impl Drop for Glass {
    fn drop(&mut self) {
        let _ = cloak(self.window(), true);
        self.send(Command::Quit);
        // Nothing is ever sent: this is the end of the thread. One that hangs keeps its event.
        if self.ended.recv_timeout(Duration::from_secs(if cfg!(test) { 60 } else { 1 })) == Err(RecvTimeoutError::Disconnected) {
            // SAFETY: the thread that waited for it is gone, and so is the handler that set it.
            let _ = unsafe { CloseHandle(self.wake) };
        }
    }
}

fn cloak(hwnd: HWND, on: bool) -> Result<()> {
    dwm_set(hwnd, DWMWA_CLOAK, on as i32)
}

/// Gives waiting changes of the layers to Windows, and answers its messages.
fn hand_over() {
    let mut m = MSG::default();
    // SAFETY: the message loop of this thread.
    unsafe {
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&m);
        }
    }
}

/// The window and what is drawn in it, on the drawing thread.
struct Pane {
    view: View,
    wake: HANDLE,
    turn: Arc<AtomicU32>,
    settings: UISettings,
    watch: i64,
    area: RECT,
    /// Between an opening and its end.
    open: bool,
    /// The last: what lies in it goes first.
    window: Window,
}

struct Window(HWND);

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: our own window, on its thread.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

impl Pane {
    fn new(queue: &mut Option<DispatcherQueueController>, turn: &Arc<AtomicU32>, wake: HANDLE, to: &Sender<Command>) -> Result<Pane> {
        if queue.is_none() {
            *queue = Some(live::queue()?);
        }
        let settings = attempt(UISettings::new)?;
        let window = Window(window()?);
        let view = View::new(Some(Stage::new(window.0)?), wake)?;
        let (to, event) = (to.clone(), wake.0 as usize);
        let changed = TypedEventHandler::new(move |_, _| {
            let _ = to.send(Command::Transparency);
            // SAFETY: the handler is taken away before the event is closed.
            let _ = unsafe { SetEvent(HANDLE(event as _)) };
            Ok(())
        });
        let watch = attempt(|| settings.AdvancedEffectsEnabledChanged(&changed))?;
        let mut pane = Pane { view, wake, turn: turn.clone(), settings, watch, area: RECT::default(), open: false, window };
        pane.warm()?;
        Ok(pane)
    }

    fn solid(&self) -> bool {
        !self.settings.AdvancedEffectsEnabled().unwrap_or(true)
    }

    /// An opening that nobody sees, with something of every kind in it: drivers and fonts do much of their work at the first use.
    fn warm(&mut self) -> Result<()> {
        let mut area = RECT::default();
        // SAFETY: a RECT of ours, and a query.
        let scale = unsafe {
            SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&raw mut area).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))?;
            // Tests draw on the processor: a small one.
            if cfg!(test) { 0.5 } else { GetDpiForSystem() as f32 / 96.0 }
        };
        let at = |x: i32, y: i32, w: i32, h: i32| {
            let [l, t, r, b] = [x, y, x + w, y + h].map(|v| (v as f32 * scale) as i32);
            RECT { left: area.left + l, top: area.top + t, right: area.left + r, bottom: area.top + b }
        };
        let row = |y, sign| Row {
            place: at(28, y, 269, 40),
            kind: Kind::Ready,
            sign,
            sign_size: (20.0 * scale) as i32,
            pad: 0,
            gap: 0,
            text: "Aa".into(),
            second: "Aa".into(),
            note: String::new(),
            end: End::Right,
            open: false,
            hue: None,
        };
        let icon = Arc::new(Icon { size: 1, px: vec![0] });
        let rows = vec![row(140, Sign::Drawn(Drawn::Pin, [1.0; 3])), row(180, Sign::Icon(icon.clone()))];
        // As large as the menu, so that it can take over this canvas, and away from the edges, where the canvas would be cut.
        let panel = Plate { place: at(30, 30, 535, 669), corner: Plate::PANEL, field: false, focus: false };
        let scene = Scene {
            place: panel.place,
            scale,
            text: scale,
            title: Words::default(),
            avatar: Some((at(24, 24, 40, 40), icon)),
            plates: vec![Plate { place: at(24, 72, 511, 36), corner: Plate::SMALL, field: true, focus: false }],
            rows,
            captions: vec![],
            rules: vec![at(30, 300, 202, 1)],
            search: None,
            held: false,
            zone: None,
        };
        let from = From { point: POINT { x: panel.place.right, y: at(0, 160, 0, 0).top }, side: Side::Right, plate: panel };
        let place = at(556, 130, 233, 52);
        let list = List { id: 0, place, text: scale, rows: vec![Row { place, ..row(0, Sign::None) }], from: Some(from) };
        self.draw(scene, area, true)?;
        if let Some(s) = self.view.state() {
            s.lit(Some(Lit::Row(0)));
        }
        self.view.list(list);
        self.view.frame(0.03)?;
        self.view.close()
    }

    /// Everything of an opening but showing it.
    fn draw(&mut self, scene: Scene, area: RECT, moving: bool) -> Result<()> {
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: a struct with its size.
        unsafe { GetMonitorInfoW(MonitorFromRect(&scene.place, MONITOR_DEFAULTTONEAREST), &mut m).ok()? };
        let on = m.rcMonitor;
        let area = RECT { left: area.left.max(on.left), top: area.top.max(on.top), right: area.right.min(on.right), bottom: area.bottom.min(on.bottom) };
        // It stays shown, only cloaked, so there is nothing to do most times: 2 ms.
        if self.area != area {
            // SAFETY: our own window, cloaked.
            unsafe { attempt(|| SetWindowPos(self.window.0, Some(HWND_TOPMOST), area.left, area.top, area.right - area.left, area.bottom - area.top, SWP_NOACTIVATE | SWP_SHOWWINDOW))? };
            self.area = area;
        }
        let solid = self.solid();
        self.view.open(scene, area, moving, solid)?;
        hand_over();
        Ok(())
    }

    fn uncloak(&self, turn: u32) -> Result<()> {
        #[cfg(test)]
        fault::shown()?;
        if !claim(&self.turn, turn) {
            return Err(E_ABORT.into());
        }
        cloak(self.window.0, false)?;
        if self.turn.load(Ordering::SeqCst) != turn.wrapping_add(1) {
            // It was closed meanwhile.
            cloak(self.window.0, true)?;
            return Err(E_ABORT.into());
        }
        // SAFETY: waits until Windows has shown it.
        let _ = unsafe { DwmFlush() };
        Ok(())
    }

    /// Until the end: None. Or until the device is lost: whether the menu was open.
    fn run(&mut self, commands: &Receiver<Command>, ready: &AtomicI32) -> Option<bool> {
        let (mut busy, mut last, mut shown) = (false, Instant::now(), 0);
        loop {
            hand_over();
            let mut changed = false;
            loop {
                let mut news = false;
                while let Ok(c) = commands.try_recv() {
                    match c {
                        Command::Quit => return None,
                        Command::Retry => ready.store(S_OK.0, Ordering::SeqCst),
                        Command::Open { scene, area, moving, turn, reply } => {
                            // It may have been given up long ago, while the glass was being made or the driver hung.
                            let wanted = self.turn.load(Ordering::SeqCst) == turn;
                            let r = if wanted { self.draw(scene, area, moving).and_then(|_| self.uncloak(turn)) } else { Err(E_ABORT.into()) };
                            self.open = r.is_ok();
                            (last, news, shown) = (Instant::now(), true, turn.wrapping_add(1));
                            let _ = reply.send(r);
                        }
                        Command::Close => {
                            self.open = false;
                            if self.view.close().is_err() {
                                return Some(false);
                            }
                        }
                        // SAFETY: our own window.
                        Command::Raise => unsafe {
                            let _ = SetWindowPos(self.window.0, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                        },
                        Command::Transparency => {
                            if self.open && self.solid() && self.view.harden().is_err() {
                                return Some(true);
                            }
                        }
                        c => news |= self.open && self.take(c),
                    }
                }
                changed |= news;
                if !news || !self.open {
                    break;
                }
                // New words take 2 ms. A list comes right after the row that opens: whatever has come meanwhile belongs to the same frame.
                if self.view.pages().is_err() {
                    return Some(true);
                }
            }
            // Not for an opening that has been closed meanwhile.
            if self.open && self.turn.load(Ordering::SeqCst) == shown && self.view.complete().is_err() {
                return Some(true);
            }
            if self.open && (changed || busy) {
                let now = Instant::now();
                let dt = (now - last).as_secs_f32().clamp(0.001, 0.034);
                last = now;
                match self.view.frame(dt) {
                    Ok(more) => busy = more,
                    Err(_) => return Some(true),
                }
            } else {
                busy = false;
                // The driver wakes us too.
                if self.view.lost() {
                    return Some(self.open);
                }
            }
            if !busy {
                // SAFETY: waits for our event or for a message.
                unsafe { MsgWaitForMultipleObjects(Some(&[self.wake]), false, INFINITE, QS_ALLINPUT) };
                last = Instant::now();
            }
        }
    }

    fn take(&mut self, c: Command) -> bool {
        match c {
            Command::Update(s) => self.view.update(s),
            Command::List(l) => self.view.list(l),
            c => {
                let Some(s) = self.view.state() else { return false };
                match c {
                    Command::Lit(to) => return s.lit(to),
                    Command::Pointer(at) => s.pointer(at),
                    Command::Press(down) => s.press(down),
                    Command::Unlist(id) => s.unlist(id),
                    _ => return false,
                }
            }
        }
        true
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        let _ = self.settings.RemoveAdvancedEffectsEnabledChanged(self.watch);
    }
}

/// Over everything, cloaked, and only to be looked at.
fn window() -> Result<HWND> {
    // SAFETY: a window class and a window of ours; registering the class again fails harmlessly.
    unsafe {
        let class = WNDCLASSW { lpfnWndProc: Some(on_glass), lpszClassName: w!("TrueStart.Aquarium"), ..Default::default() };
        RegisterClassW(&class);
        // Layered and transparent together: the pointer goes through, also to windows of other programs.
        let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
        let hwnd = attempt(|| CreateWindowExW(ex, class.lpszClassName, None, WS_POPUP, 0, 0, 1, 1, None, None, None, None))?;
        let dressed = attempt(|| cloak(hwnd, true)).and_then(|_| attempt(|| SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)));
        if let Err(e) = dressed {
            let _ = DestroyWindow(hwnd);
            return Err(e);
        }
        Ok(hwnd)
    }
}

unsafe extern "system" fn on_glass(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        // SAFETY: answers with an object of ours; screen readers find the windows under it instead.
        WM_GETOBJECT if lp.0 as i32 == UiaRootObjectId => unsafe { UiaReturnRawElementProvider(h, wp, lp, &IRawElementProviderSimple::from(Unread(h.0 as isize))) },
        WM_GETOBJECT => LRESULT(0),
        // SAFETY: forwarding the message.
        _ => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}

/// Tells screen readers that the window is neither a control nor content.
#[implement(IRawElementProviderSimple)]
struct Unread(isize);

impl IRawElementProviderSimple_Impl for Unread_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        Err(Error::empty())
    }

    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(if [UIA_IsControlElementPropertyId, UIA_IsContentElementPropertyId].contains(&id) { false.into() } else { VARIANT::default() })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        // SAFETY: a live window of ours.
        unsafe { UiaHostProviderFromHwnd(HWND(self.0 as _)) }
    }
}

/// Tests let the n-th call that makes something fail, on this thread and on the drawing thread it starts.
#[cfg(test)]
mod fault {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        /// Calls until the one that fails; below 0: none does. Shared with the drawing thread.
        pub static LEFT: RefCell<Arc<AtomicI32>> = RefCell::new(Arc::new(AtomicI32::new(-1)));
    }

    pub fn set(n: i32) {
        LEFT.with_borrow(|l| l.store(n, Ordering::SeqCst));
    }

    pub fn left() -> i32 {
        LEFT.with_borrow(|l| l.load(Ordering::SeqCst))
    }

    pub fn next() -> Result<()> {
        let left = left();
        set((left - 1).max(-1));
        if left == 0 { Err(BROKEN.into()) } else { Ok(()) }
    }

    /// No test shows a window. Another error if one was swallowed on the way here.
    pub fn shown() -> Result<()> {
        Err(if left() < 0 { E_UNEXPECTED } else { E_ACCESSDENIED }.into())
    }

    pub const BROKEN: HRESULT = HRESULT(0x8BADF00Du32 as i32);
}
