//! Shell icons: an LRU of HBITMAPs on the UI thread, filled by one worker thread.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{self, Sender};

use windows::Win32::Foundation::{HWND, LPARAM, SIZE};
use windows::Win32::Graphics::Gdi::{DeleteObject, HBITMAP};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY};
use windows::core::PCWSTR;

use crate::messages::WM_APP_ICON;
use crate::win::{post_box, wide};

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

/// An owned GDI bitmap, deleted when the cache drops it.
pub struct Bitmap(HBITMAP);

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
        let tx = w.get_or_insert_with(|| spawn(ui.0 as isize));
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
    CACHE.with(|c| c.borrow_mut().put(k.clone(), Bitmap(HBITMAP(h as _))));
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

fn spawn(ui: isize) -> Sender<Job> {
    let (tx, rx) = mpsc::channel::<Job>();
    std::thread::spawn(move || {
        // SAFETY: the thread lives for the process; COM stays initialised for it.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut queue = Vec::new();
        loop {
            // Asked for last, extracted first: what has just opened overtakes the rest.
            for job in rx.try_iter() {
                let at = if job.1 { 0 } else { queue.len() };
                queue.insert(at, job);
            }
            let Some((generation, _, k)) = queue.pop().or_else(|| rx.recv().ok()) else { return };
            if generation != GENERATION.load(Relaxed) {
                continue; // queued before a hide
            }
            // A failed item is skipped.
            let Ok(h) = extract(&k) else { continue };
            if post_box(HWND(ui as _), WM_APP_ICON, (k, h.0 as isize)).is_err() {
                drop(Bitmap(h));
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;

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
