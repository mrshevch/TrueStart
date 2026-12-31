//! The glass of the look "Aquarium" as the UI thread holds it. Panel and menus share it, and the panel is borrowed while a menu is open.

use std::cell::{Cell, RefCell};

use windows::Win32::Foundation::{HWND, POINT, RECT};

use super::aqua::{Glass, List, Lit, Plate, Scene};
use super::light;
use crate::config::{Animation, Look, Render};
use crate::messages::WM_APP_GLASS;

#[derive(Clone, Copy, PartialEq)]
enum State {
    Closed,
    /// It shows the panel, and its lists.
    Panel,
    /// It shows a menu without the panel: that of the tray icon.
    Menu,
    /// It could not be drawn: until the panel closes it is "Living light", with its lists.
    Dry,
}

thread_local! {
    static GLASS: RefCell<Option<Glass>> = const { RefCell::new(None) };
    static STATE: Cell<State> = const { Cell::new(State::Closed) };
    /// What the panel and the menus have chosen. A line of a menu goes first.
    static ROW: Cell<Option<usize>> = const { Cell::new(None) };
    static LINE: Cell<Option<Lit>> = const { Cell::new(None) };
    /// The plate from which the next list of the panel grows.
    static ROOT: RefCell<Option<Plate>> = const { RefCell::new(None) };
}

/// Is it the look in use, as far as anybody can tell without trying?
pub fn wanted(render: Render) -> bool {
    light::chosen() == Look::Aquarium && render == Render::Hardware && !light::contrast_theme()
}

/// Makes the glass where the look needs it, and gives it back where it does not. Not while a menu is open.
pub fn prepare(owner: HWND, render: Render) {
    let wanted = wanted(render);
    if STATE.get() == State::Closed && wanted != GLASS.with(|g| g.borrow().is_some()) {
        // Letting go waits for its thread, and the menu must not.
        let old = GLASS.take();
        std::thread::spawn(move || drop(old));
        GLASS.set(if wanted { Glass::new(owner, WM_APP_GLASS).ok() } else { None });
    }
}

/// Before the program ends.
pub fn end() {
    drop(GLASS.take());
}

/// May the next menu be drawn by it?
pub fn ready() -> bool {
    STATE.get() == State::Closed && light::chosen() == Look::Aquarium && !light::contrast_theme() && GLASS.with(|g| g.borrow().as_ref().is_some_and(Glass::ready))
}

/// It is what one sees right now.
pub fn on() -> bool {
    matches!(STATE.get(), State::Panel | State::Menu)
}

/// The menu of the tray icon: its first list is the sheet itself.
pub fn alone() -> bool {
    STATE.get() == State::Menu
}

/// This menu has another look, and so has every list of it, until it closes.
pub fn dry() {
    STATE.set(State::Dry);
}

/// Before the size of that menu is known.
pub fn claim() {
    STATE.set(State::Menu);
}

fn send(f: impl FnOnce(&Glass)) {
    if on() {
        GLASS.with(|g| g.borrow().as_ref().map(f));
    }
}

/// False: nothing is seen, and nothing will be until `close`.
pub fn open(scene: Scene, area: RECT, meanwhile: impl FnOnce()) -> bool {
    let done = GLASS.with(|g| g.borrow().as_ref().is_some_and(|g| g.open(scene, area, moving(), meanwhile).is_ok()));
    STATE.set(match (done, alone()) {
        (true, true) => State::Menu,
        (true, false) => State::Panel,
        _ => State::Dry,
    });
    done
}

pub fn close() {
    send(Glass::close);
    STATE.set(State::Closed);
    ROW.set(None);
    LINE.set(None);
}

pub fn moving() -> bool {
    light::animation() == Animation::On
}

pub fn update(scene: Scene) {
    send(|g| g.update(scene));
}

pub fn list(list: List) {
    send(|g| g.list(list));
}

pub fn unlist(id: u64) {
    send(|g| g.unlist(id));
}

pub fn pointer(at: Option<POINT>) {
    send(|g| g.pointer(at));
}

pub fn press(down: bool) {
    send(|g| g.press(down));
}

/// A menu of Windows has come above it.
pub fn raise() {
    send(Glass::raise);
}

pub fn row(to: Option<usize>) {
    ROW.set(to);
    lit();
}

pub fn chosen_line() -> Option<Lit> {
    LINE.get()
}

pub fn line(to: Option<Lit>) {
    LINE.set(to);
    lit();
}

fn lit() {
    send(|g| g.lit(LINE.get().or(ROW.get().map(Lit::Row))));
}

/// The next list grows from `plate`.
pub fn root(plate: Plate) {
    ROOT.set(Some(plate));
}

pub fn from() -> Option<Plate> {
    ROOT.with(|r| r.borrow().clone())
}
