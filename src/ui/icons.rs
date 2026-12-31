//! Shell icons: an LRU of HBITMAPs on the UI thread, filled by a worker thread; behind a stuck one a new one goes on.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, SIZE};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Gdi::{DeleteObject, HBITMAP};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY};
use windows::core::PCWSTR;

use super::aqua::Icon;
use super::light;
use crate::messages::WM_APP_ICON;
use crate::win::{com_thread, post_box, wide};

pub struct Lru<K, V> {
    cap: usize,
    tick: u64,
    map: HashMap<K, (u64, V)>,
}

impl<K: Eq + Hash + Clone, V> Lru<K, V> {
    pub fn new(cap: usize) -> Self {
        Lru { cap, tick: 0, map: HashMap::new() }
    }

    pub fn get(&mut self, k: &K) -> Option<&V> {
        self.tick += 1;
        let t = self.tick;
        self.map.get_mut(k).map(|e| {
            e.0 = t;
            &e.1
        })
    }

    pub fn put(&mut self, k: K, v: V) {
        self.tick += 1;
        if self.map.len() >= self.cap && !self.map.contains_key(&k) {
            // O(cap) scan; cap is 512 and puts are rare (one per extracted icon).
            if let Some(old) = self.map.iter().min_by_key(|(_, e)| e.0).map(|(k, _)| k.clone()) {
                self.map.remove(&old);
            }
        }
        self.map.insert(k, (self.tick, v));
    }
}

/// Shell parsing name (path or `shell:` URI) and size in physical pixels.
pub type Key = (String, u32);

/// An owned GDI bitmap, deleted when the cache drops it, the colour of its light, and its pixels once "Aquarium" has asked for them.
pub struct Bitmap(HBITMAP, Option<D2D1_COLOR_F>, OnceCell<Arc<Icon>>);

impl Drop for Bitmap {
    fn drop(&mut self) {
        // An open menu may still draw this handle, and GDI reuses handle values: defer the delete.
        if HOLD.with(Cell::get) {
            return GRAVE.with(|g| g.borrow_mut().push(self.0));
        }
        // SAFETY: we own the handle; nothing else deletes it.
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}

/// Generation, whether it waits behind everything else, icon.
type Job = (u64, bool, Key);

/// Bumped on hide: queued extractions from an older generation are skipped by the worker.
static GENERATION: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static CACHE: RefCell<Lru<Key, Bitmap>> = RefCell::new(Lru::new(512));
    /// Requested and not yet arrived; failed extractions stay here, so they are not retried this session.
    static PENDING: RefCell<HashSet<Key>> = RefCell::new(HashSet::new());
    static WORKER: RefCell<Option<Sender<Job>>> = const { RefCell::new(None) };
    /// A cascade is tracking: its menus share cached handles, so dropped bitmaps wait in GRAVE.
    static HOLD: Cell<bool> = const { Cell::new(false) };
    static GRAVE: RefCell<Vec<HBITMAP>> = const { RefCell::new(Vec::new()) };
}

/// While a cascade tracks, keep dropped bitmaps alive; on release delete them.
pub fn hold(on: bool) {
    HOLD.set(on);
    if !on {
        for h in GRAVE.with(|g| std::mem::take(&mut *g.borrow_mut())) {
            // SAFETY: owned handles whose menus are destroyed.
            unsafe {
                let _ = DeleteObject(h.into());
            }
        }
    }
}

/// Panel hidden: nobody waits for the queued extractions. What is cached stays; the cap bounds it.
pub fn drop_queued() {
    GENERATION.fetch_add(1, Relaxed);
    PENDING.with(|p| p.borrow_mut().clear());
}

/// Programs changed, so any icon may have: the next `request` extracts it again.
pub fn forget() {
    CACHE.with(|c| c.borrow_mut().map.clear());
}

/// The cached bitmap; valid until the next `forget` or `put` on this thread.
pub fn cached(k: &Key) -> Option<HBITMAP> {
    CACHE.with(|c| c.borrow_mut().get(k).map(|b| b.0))
}

/// The colour a row with this icon glows in, if the icon is there and has one.
pub fn hue(k: &Key) -> Option<D2D1_COLOR_F> {
    CACHE.with(|c| c.borrow_mut().get(k)?.1)
}

/// The pixels of a cached icon, which outlive the cache.
pub fn picture(k: &Key) -> Option<Arc<Icon>> {
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        let b = c.get(k)?;
        let made = || {
            let (px, w) = light::pixels(b.0);
            Arc::new(Icon { size: w as u32, px })
        };
        Some(b.2.get_or_init(made).clone())
    })
}

/// Queues an extraction unless the icon is cached or already requested; the result arrives as WM_APP_ICON.
/// `idle`: nobody looks at it yet, so it waits behind everything else.
pub fn request(ui: HWND, k: Key, idle: bool) {
    if cached(&k).is_some() || !PENDING.with(|p| p.borrow_mut().insert(k.clone())) {
        return;
    }
    send(ui, k, idle);
}

/// Extracts an icon that may have changed again; the cached one stays until it arrives.
pub fn reload(ui: HWND, k: Key) {
    if PENDING.with(|p| p.borrow_mut().insert(k.clone())) {
        send(ui, k, false);
    }
}

fn send(ui: HWND, k: Key, idle: bool) {
    WORKER.with(|w| {
        let mut w = w.borrow_mut();
        let ui = ui.0 as isize;
        let tx = w.get_or_insert_with(|| {
            spawn(move |k| {
                // A failed item is skipped.
                let Ok(h) = extract(&k) else { return };
                if post_box(HWND(ui as _), WM_APP_ICON, (k, h.0 as isize)).is_err() {
                    drop(Bitmap(h, None, OnceCell::new()));
                }
            })
        });
        let _ = tx.send((GENERATION.load(Relaxed), idle, k));
    });
}

/// Reclaims a WM_APP_ICON payload into the cache and returns its key.
///
/// # Safety
/// `lp` must be the `Box<(Key, isize)>` posted by the worker, reclaimed exactly once.
pub unsafe fn on_result(lp: LPARAM) -> Key {
    // SAFETY: per the contract above.
    let (k, h) = *unsafe { Box::from_raw(lp.0 as *mut (Key, isize)) };
    PENDING.with(|p| p.borrow_mut().remove(&k));
    CACHE.with(|c| c.borrow_mut().put(k.clone(), Bitmap(HBITMAP(h as _), light::of(HBITMAP(h as _)), OnceCell::new())));
    k
}

fn extract(k: &Key) -> windows::core::Result<HBITMAP> {
    let w = wide(&k.0);
    let px = k.1 as i32;
    // SAFETY: NUL-terminated name; COM is initialised on the worker thread.
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None)?;
        f.GetImage(SIZE { cx: px, cy: px }, SIIGBF_ICONONLY)
    }
}

/// A dead share holds an extraction for 20 s and more: after this time the others go on without it.
const LIMIT: Duration = Duration::from_secs(1);

/// Is the worker at a job?
type Busy = Arc<(Mutex<bool>, Condvar)>;

/// A thread that does `work` for each job; it ends when its sender is dropped.
fn worker(work: impl Fn(Key) + Send + 'static) -> (Sender<Job>, Busy) {
    let (tx, rx) = mpsc::channel::<Job>();
    let busy = Busy::default();
    let mine = busy.clone();
    com_thread(move || {
        for (_, _, k) in rx {
            work(k);
            *mine.0.lock().unwrap() = false;
            mine.1.notify_one();
        }
    });
    (tx, busy)
}

/// The queue in front of the workers. `work` extracts and delivers one icon.
fn spawn(work: impl Fn(Key) + Clone + Send + 'static) -> Sender<Job> {
    let (tx, rx) = mpsc::channel::<Job>();
    std::thread::spawn(move || {
        let mut queue = Vec::new();
        let mut current = worker(work.clone());
        // Left behind over LIMIT: each still delivers its icon, then ends.
        let mut stuck: Vec<(Key, Busy)> = Vec::new();
        loop {
            // Asked for last, extracted first: what has just opened overtakes the rest.
            for job in rx.try_iter() {
                let at = if job.1 { 0 } else { queue.len() };
                queue.insert(at, job);
            }
            let Some((generation, idle, k)) = queue.pop().or_else(|| rx.recv().ok()) else { return };
            stuck.retain(|(_, busy)| *busy.0.lock().unwrap());
            // Queued before a hide, or a thread is at it already: dead ones must not pile up.
            if generation < GENERATION.load(Relaxed) || stuck.iter().any(|(s, _)| *s == k) {
                continue;
            }
            let (jobs, busy) = &current;
            *busy.0.lock().unwrap() = true;
            let _ = jobs.send((generation, idle, k.clone()));
            let late = busy.1.wait_timeout_while(busy.0.lock().unwrap(), LIMIT, |busy| *busy).unwrap().1.timed_out();
            if late {
                let (_, busy) = std::mem::replace(&mut current, worker(work.clone()));
                stuck.push((k, busy));
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn dead_icons_do_not_hold_up_the_others() {
        let (log, seen) = mpsc::channel();
        let share = Arc::new(Mutex::new(()));
        let down = share.lock().unwrap();
        let work = {
            let share = share.clone();
            move |k: Key| {
                let _ = log.send(format!("start {}", k.0));
                if k.0.starts_with("dead") {
                    drop(share.lock());
                }
                let _ = log.send(format!("done {}", k.0));
            }
        };
        let tx = spawn(work);
        // The newest generation there can be: other tests hide a panel meanwhile.
        let ask = |k: &str, idle| tx.send((u64::MAX, idle, (k.into(), 32))).unwrap();
        let next = || seen.recv_timeout(Duration::from_secs(4)).expect("held up by a dead one");

        ask("dead 1", false);
        assert_eq!(next(), "start dead 1");
        let t = Instant::now();
        // All of these wait behind it. The last one is asked for first, the idle one last.
        for (k, idle) in [("a", false), ("idle", true), ("dead 2", false), ("dead 3", false), ("b", false)] {
            ask(k, idle);
        }
        let got: Vec<_> = (0..8).map(|_| next()).collect();
        assert_eq!(got, ["start b", "done b", "start dead 3", "start dead 2", "start a", "done a", "start idle", "done idle"]);
        assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());

        // The menu is opened again: what is stuck is not started a second time.
        for k in ["c", "dead 1", "dead 2", "dead 3"] {
            ask(k, false);
        }
        assert_eq!([next(), next()], ["start c", "done c"]);

        // The late ones still come, each once, and may be asked for again.
        drop(down);
        let mut late = [next(), next(), next()];
        late.sort();
        assert_eq!(late, ["done dead 1", "done dead 2", "done dead 3"]);
        std::thread::sleep(Duration::from_millis(50)); // the report follows the delivery
        ask("dead 1", false);
        assert_eq!([next(), next()], ["start dead 1", "done dead 1"]);
    }

    #[test]
    fn a_row_glows_in_the_colour_of_its_icon() {
        // SAFETY: COM for this thread only.
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        // The folder icon of Windows is yellow.
        let get = || extract(&("C:\\Windows".into(), 48));
        // On a busy PC the shell sometimes answers E_PENDING at first.
        let h = (0..50).find_map(|_| get().inspect_err(|_| std::thread::sleep(Duration::from_millis(100))).ok()).unwrap_or_else(|| get().unwrap());
        let c = light::of(h).unwrap();
        drop(Bitmap(h, None, OnceCell::new()));
        assert!(c.r > c.b * 1.5 && c.g > c.b * 1.5, "{c:?}");
    }

    #[test]
    fn lru_evicts_least_recent() {
        let mut l = Lru::new(2);
        l.put("a", 1);
        l.put("b", 2);
        assert_eq!(l.get(&"a"), Some(&1));
        l.put("c", 3);
        assert_eq!(l.get(&"b"), None);
        assert_eq!(l.get(&"a"), Some(&1));
        assert_eq!(l.get(&"c"), Some(&3));
    }
}
