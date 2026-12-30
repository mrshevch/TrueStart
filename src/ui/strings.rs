//! All UI text in one table, Russian and English side by side: a text without one of them does not compile.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::System::SystemServices::LANG_RUSSIAN;

use crate::config::Language;

static RUSSIAN: AtomicBool = AtomicBool::new(false);

/// Sets the language of this process.
pub fn set(l: Language) {
    let ru = match l {
        Language::Ru => true,
        Language::En => false,
        // SAFETY: plain query. The low 10 bits are the language, the rest the country.
        Language::Auto => (unsafe { GetUserDefaultUILanguage() }) as u32 & 0x3FF == LANG_RUSSIAN,
    };
    RUSSIAN.store(ru, Relaxed);
}

pub fn russian() -> bool {
    RUSSIAN.load(Relaxed)
}

/// Russian, English.
pub struct Text(pub &'static str, pub &'static str);

impl Text {
    pub fn get(&self) -> &'static str {
        if russian() { self.0 } else { self.1 }
    }
}

/// The command line of the installed program: it is not on PATH, and Win+R takes this. Alone on its line, to be copied.
macro_rules! installed {
    ($flag:literal) => {
        concat!(r#""%ProgramFiles%\TrueStart\truestart.exe" "#, $flag)
    };
}

// The same in both languages.
pub const POWERSHELL: &str = "PowerShell";
pub const LANGUAGE: &str = "Язык / Language";
pub const LANGUAGE_RU: &str = "Русский";
pub const LANGUAGE_EN: &str = "English";

pub const PINNED: Text = Text("Закреплённые", "Pinned");
pub const RECENT: Text = Text("Недавние", "Recent");
pub const ALL_PROGRAMS: Text = Text("Все программы", "All apps");
pub const SEARCH_PLACEHOLDER: Text = Text("Поиск программ и параметров", "Search for apps and settings");
pub const EXPLORER: Text = Text("Проводник", "File Explorer");
pub const BROWSER: Text = Text("Браузер", "Browser");
pub const EDITOR: Text = Text("Редактор", "Editor");
pub const SETTINGS: Text = Text("Параметры", "Settings");
pub const RECYCLE_BIN: Text = Text("Корзина", "Recycle Bin");
pub const EMPTY_BIN: Text = Text("Очистить корзину", "Empty Recycle Bin");
pub const TERMINAL: Text = Text("Терминал", "Terminal");
pub const SCREENSHOT: Text = Text("Скриншот", "Screenshot");
pub const DESKTOP: Text = Text("Рабочий стол", "Desktop");
pub const DOCUMENTS: Text = Text("Документы", "Documents");
pub const DOWNLOADS: Text = Text("Загрузки", "Downloads");
pub const PICTURES: Text = Text("Изображения", "Pictures");
pub const VIDEOS: Text = Text("Видео", "Videos");
pub const MUSIC: Text = Text("Музыка", "Music");
pub const RUN: Text = Text("Выполнить…", "Run…");
pub const NOT_FOUND: Text = Text("(не найдена)", "(not found)");
/// The same in the wide letters of the look "BBS 90s".
pub const GONE: Text = Text("(нет)", "(none)");
pub const POWER: Text = Text("Выключение", "Power");
pub const LOCK: Text = Text("Заблокировать", "Lock");
pub const SLEEP: Text = Text("Спящий режим", "Sleep");
pub const SHUT_DOWN: Text = Text("Выключить", "Shut down");
pub const RESTART: Text = Text("Перезагрузить", "Restart");
pub const SIGN_OUT: Text = Text("Выйти", "Sign out");
pub const CLOSE_LIST: Text = Text("Закрыть список", "Close the list");
pub const OTHERS_SIGNED_IN: Text = Text(
    "На этом компьютере работают другие пользователи. Их несохранённые данные пропадут. Продолжить?",
    "Other users are signed in to this PC. Their unsaved work will be lost. Continue?",
);
pub const TRAY_SWITCH: Text = Text("Стандартный Пуск", "Windows Start menu");
pub const TRAY_RETURN: Text = Text("Вернуть TrueStart", "Return to TrueStart");
pub const TRAY_LOOK: Text = Text("Стиль", "Style");
pub const TRAY_LIGHT: Text = Text("Живой свет", "Living light");
pub const TRAY_FROSTED: Text = Text("Матовое стекло", "Frosted glass");
pub const TRAY_BBS: Text = Text("BBS 90-х", "BBS 90s");
pub const TRAY_SIMPLE: Text = Text("Простые меню", "Simple menus");
pub const EXPERIMENTAL: Text = Text("Эксперименты", "Experimental");
pub const TRAY_EXIT: Text = Text("Выход", "Exit");
pub const TRAY_AWAY: Text = Text("TrueStart: работает стандартный Пуск", "TrueStart: the Windows Start menu is active");
pub const OPEN_FOLDER: Text = Text("Открыть папку…", "Open folder…");
pub const RECENT_FILES: Text = Text("Недавние файлы", "Recent files");
pub const NO_RECENT_FILES: Text = Text("Здесь появятся новые и изменённые файлы", "New and changed files will appear here");
pub const LOOKING: Text = Text("Ищу файлы…", "Looking for files…");
pub const EMPTY: Text = Text("(пусто)", "(empty)");
pub const OPEN: Text = Text("Открыть", "Open");
pub const OPEN_LOCATION: Text = Text("Расположение файла", "Open file location");
pub const NEW_WINDOW: Text = Text("Открыть новое окно", "Open new window");
pub const RUN_AS_ADMIN: Text = Text("Запуск от имени администратора", "Run as administrator");
pub const PIN: Text = Text("Закрепить", "Pin");
pub const PIN_ZONE: Text = Text("Перетащите сюда, чтобы закрепить", "Drag here to pin");
pub const UNPIN: Text = Text("Открепить", "Unpin");
pub const MOVE_UP: Text = Text("Переместить вверх", "Move up");
pub const MOVE_DOWN: Text = Text("Переместить вниз", "Move down");
pub const RENDERING: Text = Text("Отрисовка", "Rendering");
pub const RENDER_GPU: Text = Text("Видеокарта (GPU)", "Graphics card (GPU)");
pub const RENDER_CPU: Text = Text("Процессор (CPU)", "Processor (CPU)");
pub const SETTING_TAG: Text = Text("Параметр", "Setting");

/// The last search row.
pub fn explorer_row(q: &str) -> String {
    if russian() { format!("Искать «{q}» в Проводнике") } else { format!("Search for “{q}” in File Explorer") }
}

pub const NOTES_TIP: Text = Text("Заметки и дела (Tab)", "Notes and to-dos (Tab)");
pub const NOTES_BACK: Text = Text("К программам (Shift+Tab)", "Back to programs (Shift+Tab)");
pub const QUICK_NOTE: Text = Text("Быстрая заметка", "Quick note");
pub const ANOTHER_NOTE: Text = Text("Ещё заметка", "Another note");
pub const ANOTHER_TODO: Text = Text("Ещё дело", "Another to-do");
pub const NEW_LIST: Text = Text("Новый список", "New list");
/// The caption of the lists, and the name of the first one.
pub const TODOS: Text = Text("Дела", "To-dos");
pub const NOTES: Text = Text("Заметки", "Notes");
/// The name of a note whose first line gives none.
pub const NOTE: Text = Text("Заметка", "Note");
pub const OPEN_NOTES: Text = Text("Открыть папку", "Open folder");
pub const OPEN_IN_EDITOR: Text = Text("Открыть в редакторе", "Open in the editor");
pub const MORE_IN_EDITOR: Text = Text("Дальше в редакторе", "More in the editor");
pub const NO_NOTES: Text = Text("Напишите вверху и нажмите Enter", "Type above and press Enter");
pub const READING_NOTES: Text = Text("Читаю заметки…", "Reading notes…");
pub const DELETE: Text = Text("Удалить", "Delete");
pub const DONE: Text = Text("сделано", "done");
pub const NOT_DONE: Text = Text("не сделано", "not done");
pub const ALL_DONE: Text = Text("Всё сделано", "All done");
pub const EMPTY_LIST: Text = Text("Пока пусто", "Nothing yet");
pub const JUST_NOW: Text = Text("Сейчас", "Just now");
pub const YESTERDAY: Text = Text("Вчера", "Yesterday");
pub const NOTES_AWAY: Text = Text("папка «Notes» недоступна.", "the folder “Notes” is not available.");
pub const FILE_BUSY: Text = Text("файл занят другой программой.", "another program is using the file.");
pub const FILE_GONE: Text = Text("файла больше нет.", "the file is gone.");
pub const NO_ACCESS: Text = Text("файл только для чтения или нет доступа.", "the file is read-only or access is denied.");
pub const DISK_FULL: Text = Text("на диске нет места.", "the disk is full.");
pub const NOT_IN_ENCODING: Text = Text("в кодировке файла нет таких символов.", "the file’s encoding lacks these characters.");
pub const LIST_TOO_LONG: Text = Text("список слишком длинный для меню.", "the list is too long for the menu.");

pub fn done_of(done: usize, all: usize) -> String {
    if russian() { format!("Сделано {done} из {all}") } else { format!("{done} of {all} done") }
}

pub fn more_lines(n: usize) -> String {
    if !russian() {
        return format!("{n} more lines");
    }
    let word = match (n % 10, n % 100) {
        (_, 11..=14) => "строк",
        (1, _) => "строка",
        (2..=4, _) => "строки",
        _ => "строк",
    };
    format!("Ещё {n} {word}")
}

/// `kept`: the text is back in its field, and with the notes switched `on` Enter tries again.
pub fn note_failed(why: &str, kept: bool, on: bool) -> String {
    match (russian(), kept, on) {
        (true, true, true) => format!("Не удалось сохранить: {why} Enter – попробовать ещё раз"),
        (true, true, false) => format!("Не удалось сохранить: {why}"),
        (true, false, _) => format!("Не получилось: {why}"),
        (false, true, true) => format!("Could not save: {why} Press Enter to try again"),
        (false, true, false) => format!("Could not save: {why}"),
        (false, false, _) => format!("That did not work: {why}"),
    }
}

pub const PIN_TO_TRUESTART: Text = Text("Закрепить в TrueStart", "Pin to TrueStart");
pub const PIN_REJECTED: Text = Text(
    "Закрепить можно только программы (.exe, .lnk) и папки с этого компьютера.",
    "Only apps (.exe, .lnk) and folders on this PC can be pinned.",
);
pub const CLI_UNKNOWN: Text = Text("неизвестный параметр", "unknown option");
pub const CLI_MISSING_PATH: Text = Text("не указан путь для", "no path given for");
pub const CLI_CONFLICT: Text = Text("несовместимые параметры", "these options cannot be used together");
pub const INSTALLED: Text = Text(
    "TrueStart установлен для всех пользователей и будет запускаться при входе в Windows.",
    "TrueStart is installed for all users and will start when you sign in to Windows.",
);
pub const UNINSTALLED: Text = Text("TrueStart удалён. Ваши настройки сохранены.", "TrueStart is uninstalled. Your settings were kept.");
pub const START_BLOCKED: Text = Text(
    concat!("Стандартный Пуск заблокирован и не занимает память.\n\nОткрыть его на время: «Стандартный Пуск» у значка TrueStart возле часов. Снять блокировку совсем, команда для окна Win+R:\n", installed!("--restore-system-start")),
    concat!("The Windows Start menu is blocked and uses no memory.\n\nTo use it for a while, click the TrueStart icon near the clock and choose Windows Start menu. To unblock it for good, press Win+R and enter:\n", installed!("--restore-system-start")),
);
pub const START_RESTORED: Text = Text(
    "Стандартный Пуск больше не заблокирован.\n\nПока TrueStart установлен, клавиша Win открывает его. Чтобы она открывала стандартный Пуск, нажмите на значок TrueStart возле часов и выберите «Стандартный Пуск».",
    "The Windows Start menu is no longer blocked.\n\nWhile TrueStart is installed, the Win key opens TrueStart. To open the Windows Start menu with it, click the TrueStart icon near the clock and choose Windows Start menu.",
);
pub const START_OFF: Text = Text(
    concat!("Стандартный Пуск не заблокирован.\n\nЗаблокировать его при установленном TrueStart, команда для окна Win+R:\n", installed!("--block-system-start")),
    concat!("The Windows Start menu is not blocked.\n\nTo block it while TrueStart is installed, press Win+R and enter:\n", installed!("--block-system-start")),
);
pub const START_UNDONE: Text = Text(
    concat!("Обновление Windows сняло блокировку стандартного Пуска.\n\nЗаблокировать снова, команда для окна Win+R:\n", installed!("--block-system-start")),
    concat!("A Windows update has unblocked the Windows Start menu.\n\nTo block it again, press Win+R and enter:\n", installed!("--block-system-start")),
);
pub const START_NEEDS_INSTALL: Text = Text(
    "сначала установите TrueStart: запустите этот же файл truestart.exe с параметром --install. Если он установлен, включите его задачи «TrueStart» и «TrueStart Keys» в Планировщике заданий. Без них клавиша Win ничего не откроет.",
    "install TrueStart first: run this same truestart.exe with the option --install. If it is installed, enable its tasks “TrueStart” and “TrueStart Keys” in Task Scheduler. Without them the Win key would open nothing.",
);
pub const START_NOT_FOUND: Text = Text("стандартный Пуск не найден в этой Windows.", "this Windows has no Start menu that TrueStart knows.");
pub const NOT_RUNNING: Text = Text("TrueStart не запущен.", "TrueStart is not running.");
pub const NOT_ACCEPTED: Text = Text("Запущенный TrueStart не принял команду. Попробуйте ещё раз.", "The running TrueStart did not accept the command. Try again.");
pub const NO_SYSTEM_FOLDER: Text = Text("системная папка не найдена", "a system folder was not found");
pub const DID_NOT_CLOSE: Text = Text("запущенный TrueStart не закрылся", "the running TrueStart did not close");
pub const DID_NOT_START: Text = Text("TrueStart установлен, но задачи входа в систему его не запустили", "TrueStart is installed, but its sign-in tasks did not start it");

pub fn start_unchanged(package: &dyn std::fmt::Display) -> String {
    if russian() { format!("Windows не изменила состояние пакета {package}") } else { format!("Windows did not change the status of the package {package}") }
}

pub fn start_half_blocked(e: &dyn std::fmt::Display, undo: &dyn std::fmt::Display) -> String {
    let cmd = installed!("--restore-system-start");
    if russian() {
        format!("{e}\n\nСтандартный Пуск мог остаться заблокированным ({undo}). Вернуть его, команда для окна Win+R:\n{cmd}")
    } else {
        format!("{e}\n\nThe Windows Start menu may still be blocked ({undo}). To bring it back, press Win+R and enter:\n{cmd}")
    }
}

pub fn failed(e: &dyn std::fmt::Display) -> String {
    if russian() { format!("Не удалось выполнить операцию: {e}") } else { format!("The operation failed: {e}") }
}

pub fn config_unreadable(e: &dyn std::fmt::Display) -> String {
    if russian() {
        format!("Файл настроек не читается, поэтому изменения не сохранятся: {e}")
    } else {
        format!("The settings file cannot be read, so changes will not be saved: {e}")
    }
}

pub fn config_not_saved(e: &dyn std::fmt::Display) -> String {
    if russian() { format!("Настройки не сохранены: {e}") } else { format!("The settings were not saved: {e}") }
}

pub fn config_reset(backup: &std::path::Path) -> String {
    let backup = backup.display();
    if russian() {
        format!("Файл настроек повреждён, поэтому меню начато заново. Старый файл сохранён:\n{backup}")
    } else {
        format!("The settings file is damaged, so the menu starts afresh. The old file was kept:\n{backup}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_boxes_name_the_tray_item() {
        for t in [START_BLOCKED, START_RESTORED] {
            assert!(t.0.contains(&format!("«{}»", TRAY_SWITCH.0)) && t.1.contains(&format!("choose {}.", TRAY_SWITCH.1)));
        }
    }

    #[test]
    fn a_note_that_is_not_saved_says_so_and_names_enter_only_where_it_works() {
        let (on, off) = (note_failed("why", true, true), note_failed("why", true, false));
        assert!(on.starts_with(&off) && on.contains("Enter") && !off.contains("Enter"), "{on} / {off}");
        assert_ne!(off, note_failed("why", false, false));
    }
}
