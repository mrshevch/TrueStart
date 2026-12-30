//! Private window messages of the panel window: posted by the hooks, the workers and the panel, handled in `app.rs`.

use windows::Win32::UI::WindowsAndMessaging::WM_APP;

/// wParam: 0 = Win key, 1 = Start button; lParam: start-rect index for 1.
pub const WM_APP_TOGGLE: u32 = WM_APP + 1;

/// Posted by the UIA handler (and others) to schedule a debounced Start-button refresh.
pub const WM_APP_REFRESH: u32 = WM_APP + 2;

/// lParam = `Box<catalog::Folder>` raw pointer posted by a catalog scan; the UI thread reclaims it.
pub const WM_APP_CATALOG: u32 = WM_APP + 3;

/// lParam = `Box<String>` app id, posted by the panel after a successful launch; the UI thread reclaims it.
pub const WM_APP_LAUNCHED: u32 = WM_APP + 4;

/// Posted by the mouse hook for a click outside the visible panel.
pub const WM_APP_CLOSE: u32 = WM_APP + 5;

/// lParam = `Box<(ContextTarget, ContextAction)>` pin edit from a context menu; the UI thread reclaims it.
pub const WM_APP_PIN: u32 = WM_APP + 6;

/// lParam = `Box<(PinnedProgram, usize)>`: a program and its new place among the pinned ones, after a drag; the UI thread reclaims it.
pub const WM_APP_PLACE: u32 = WM_APP + 14;

/// lParam = `Box<(icons::Key, isize)>` extracted icon posted by the icon worker; reclaimed by `icons::on_result`.
pub const WM_APP_ICON: u32 = WM_APP + 7;

/// wParam = `Render` discriminant chosen in the tray menu; the app saves it and switches the target.
pub const WM_APP_RENDER: u32 = WM_APP + 8;

/// wParam = `Language` discriminant chosen in the tray menu; the app saves it and applies it.
pub const WM_APP_LANGUAGE: u32 = WM_APP + 11;

/// From the tray icon (`tray::on_message`).
pub const WM_APP_TRAY: u32 = WM_APP + 12;

/// "Simple menus" chosen in the tray menu: the app turns it on or off and saves it.
pub const WM_APP_MENUS: u32 = WM_APP + 15;

/// wParam = `Look` discriminant chosen in the tray menu; the app saves it and applies it.
pub const WM_APP_LIGHT: u32 = WM_APP + 17;

/// lParam = `Box<notes::Reply>` from the notes worker; the UI thread reclaims it.
pub const WM_APP_NOTES: u32 = WM_APP + 16;

/// "Notes" chosen among the experiments of the tray menu; wParam: 1 = on. The app takes it over and saves it.
pub const WM_APP_NOTES_ON: u32 = WM_APP + 18;

/// The saved `away::Mode` changed: the app takes it over.
pub const WM_APP_MODE: u32 = WM_APP + 13;

/// lParam = `Box<(Option<Handler>, Option<Handler>)>`: the default browser and editor, from a worker.
pub const WM_APP_DEFAULTS: u32 = WM_APP + 9;

/// lParam = `Box<Vec<(PathBuf, (String, bool))>>`: name and existence of the pinned folders, from a worker.
pub const WM_APP_FOLDERS: u32 = WM_APP + 10;
