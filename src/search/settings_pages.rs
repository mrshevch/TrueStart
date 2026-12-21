//! Curated `ms-settings:` pages for search. Windows has no public API for the Settings index.

pub struct Page {
    pub uri: &'static str,
    pub ru: &'static str,
    pub en: &'static str,
    pub keywords: &'static [&'static str],
}

const fn p(uri: &'static str, ru: &'static str, en: &'static str, keywords: &'static [&'static str]) -> Page {
    Page { uri, ru, en, keywords }
}

pub static PAGES: &[Page] = &[
    p("ms-settings:display", "Дисплей", "Display", &["экран", "разрешение", "масштаб", "яркость", "monitor", "resolution", "brightness"]),
    p("ms-settings:sound", "Звук", "Sound", &["динамики", "микрофон", "громкость", "speakers", "volume", "audio"]),
    p("ms-settings:notifications", "Уведомления", "Notifications", &["оповещения", "alerts"]),
    p("ms-settings:powersleep", "Питание и спящий режим", "Power & sleep", &["электропитание", "сон", "power", "sleep"]),
    p("ms-settings:storagesense", "Память", "Storage", &["диск", "хранилище", "очистка", "disk", "cleanup"]),
    p("ms-settings:bluetooth", "Bluetooth и устройства", "Bluetooth & devices", &["блютуз", "устройства", "devices"]),
    p("ms-settings:printers", "Принтеры и сканеры", "Printers & scanners", &["принтер", "печать", "printer", "print"]),
    p("ms-settings:mousetouchpad", "Мышь", "Mouse", &["указатель", "курсор", "cursor", "pointer"]),
    p("ms-settings:devices-touchpad", "Сенсорная панель", "Touchpad", &["тачпад", "жесты", "gestures"]),
    p("ms-settings:pen", "Перо и Windows Ink", "Pen & Windows Ink", &["стилус", "планшет", "tablet", "stylus"]),
    p("ms-settings:typing", "Ввод", "Typing", &["клавиатура", "автозамена", "keyboard", "autocorrect"]),
    p("ms-settings:autoplay", "Автозапуск", "AutoPlay", &["носители", "флешка", "removable"]),
    p("ms-settings:mobile-devices", "Мобильные устройства", "Mobile devices", &["телефон", "связь с телефоном", "phone", "phone link"]),
    p("ms-settings:network-status", "Состояние сети", "Network status", &["сеть", "интернет", "network", "internet"]),
    p("ms-settings:network-wifi", "Wi-Fi", "Wi-Fi", &["вайфай", "беспроводная сеть", "wireless"]),
    p("ms-settings:network-ethernet", "Ethernet", "Ethernet", &["кабель", "проводная сеть", "lan"]),
    p("ms-settings:network-vpn", "VPN", "VPN", &["впн", "виртуальная частная сеть"]),
    p("ms-settings:network-proxy", "Прокси-сервер", "Proxy", &["прокси", "proxy server"]),
    p("ms-settings:network-mobilehotspot", "Мобильный хот-спот", "Mobile hotspot", &["точка доступа", "раздача интернета", "hotspot"]),
    p("ms-settings:network-airplanemode", "Режим в самолете", "Airplane mode", &["авиарежим", "самолёт", "flight"]),
    p("ms-settings:datausage", "Использование данных", "Data usage", &["трафик", "лимит", "traffic"]),
    p("ms-settings:personalization-background", "Фон", "Background", &["обои", "рабочий стол", "wallpaper", "desktop"]),
    p("ms-settings:personalization-colors", "Цвета", "Colors", &["акцент", "тёмная тема", "dark mode", "accent"]),
    p("ms-settings:themes", "Темы", "Themes", &["оформление", "personalization", "персонализация"]),
    p("ms-settings:lockscreen", "Экран блокировки", "Lock screen", &["заставка", "блокировка", "lock"]),
    p("ms-settings:personalization-start", "Пуск", "Start", &["меню пуск", "start menu"]),
    p("ms-settings:taskbar", "Панель задач", "Taskbar", &["значки", "трей", "tray", "icons"]),
    p("ms-settings:fonts", "Шрифты", "Fonts", &["шрифт", "font", "typeface"]),
    p("ms-settings:appsfeatures", "Установленные приложения", "Installed apps", &["программы", "удалить", "компоненты", "programs", "uninstall"]),
    p("ms-settings:defaultapps", "Приложения по умолчанию", "Default apps", &["по умолчанию", "браузер", "browser", "default"]),
    p("ms-settings:startupapps", "Автозагрузка", "Startup apps", &["автозапуск программ", "startup"]),
    p("ms-settings:optionalfeatures", "Дополнительные компоненты", "Optional features", &["компоненты", "features"]),
    p("ms-settings:yourinfo", "Ваши данные", "Your info", &["учётная запись", "аккаунт", "профиль", "account", "profile"]),
    p("ms-settings:signinoptions", "Варианты входа", "Sign-in options", &["пароль", "пин-код", "windows hello", "password", "pin"]),
    p("ms-settings:emailandaccounts", "Электронная почта и учётные записи", "Email & accounts", &["почта", "аккаунты", "mail"]),
    p("ms-settings:dateandtime", "Дата и время", "Date & time", &["часы", "часовой пояс", "clock", "time zone"]),
    p("ms-settings:regionformatting", "Регион", "Region", &["формат даты", "страна", "country", "format"]),
    p("ms-settings:regionlanguage", "Язык и ввод", "Language & region", &["язык", "раскладка", "language", "layout"]),
    p("ms-settings:speech", "Речь", "Speech", &["голос", "распознавание", "voice"]),
    p("ms-settings:gaming-gamebar", "Игровая панель", "Game Bar", &["игры", "запись экрана", "gaming", "games"]),
    p("ms-settings:gaming-gamemode", "Игровой режим", "Game Mode", &["игры", "gaming"]),
    p("ms-settings:easeofaccess-display", "Специальные возможности: дисплей", "Accessibility: display", &["размер текста", "text size", "accessibility"]),
    p("ms-settings:easeofaccess-mousepointer", "Указатель мыши и сенсорный ввод", "Mouse pointer & touch", &["размер курсора", "cursor size"]),
    p("ms-settings:easeofaccess-narrator", "Экранный диктор", "Narrator", &["диктор", "чтение с экрана", "screen reader"]),
    p("ms-settings:easeofaccess-magnifier", "Экранная лупа", "Magnifier", &["лупа", "увеличение", "zoom"]),
    p("ms-settings:easeofaccess-colorfilter", "Цветовые фильтры", "Color filters", &["дальтонизм", "оттенки серого", "colorblind"]),
    p("ms-settings:easeofaccess-highcontrast", "Контрастные темы", "Contrast themes", &["высокая контрастность", "high contrast"]),
    p("ms-settings:easeofaccess-keyboard", "Специальные возможности: клавиатура", "Accessibility: keyboard", &["залипание клавиш", "экранная клавиатура", "sticky keys", "on-screen keyboard"]),
    p("ms-settings:privacy-general", "Конфиденциальность", "Privacy", &["приватность", "разрешения", "permissions"]),
    p("ms-settings:privacy-location", "Расположение", "Location", &["геолокация", "местоположение", "gps"]),
    p("ms-settings:privacy-webcam", "Камера", "Camera", &["веб-камера", "webcam", "privacy"]),
    p("ms-settings:privacy-microphone", "Микрофон", "Microphone", &["запись звука", "mic", "privacy"]),
    p("ms-settings:privacy-notifications", "Доступ к уведомлениям", "Notification access", &["privacy"]),
    p("ms-settings:privacy-speech", "Голосовые функции в Интернете", "Online speech recognition", &["распознавание речи", "privacy"]),
    p("ms-settings:windowsupdate", "Центр обновления Windows", "Windows Update", &["обновления", "updates", "upgrade"]),
    p("ms-settings:delivery-optimization", "Оптимизация доставки", "Delivery Optimization", &["обновления", "updates"]),
    p("ms-settings:backup", "Архивация", "Backup", &["резервная копия", "резервное копирование", "backup", "onedrive"]),
    p("ms-settings:troubleshoot", "Устранение неполадок", "Troubleshoot", &["диагностика", "неполадки", "fix", "problems"]),
    p("ms-settings:recovery", "Восстановление", "Recovery", &["сброс", "вернуть пк в исходное состояние", "reset", "restore"]),
    p("ms-settings:activation", "Активация", "Activation", &["лицензия", "ключ продукта", "license", "product key"]),
    p("ms-settings:about", "О системе", "About", &["характеристики", "версия windows", "имя компьютера", "specs", "device name", "version"]),
    p("ms-settings:multitasking", "Многозадачность", "Multitasking", &["окна", "рабочие столы", "snap", "virtual desktops"]),
    p("ms-settings:clipboard", "Буфер обмена", "Clipboard", &["история буфера", "copy", "paste"]),
    p("ms-settings:crossdevice", "Совместное использование с устройствами рядом", "Nearby sharing", &["обмен с окружением", "поделиться", "share"]),
    p("ms-settings:quietmomentshome", "Фокусировка", "Focus", &["не беспокоить", "помощник по фокусировке", "do not disturb", "focus assist"]),
    p("ms-settings:batterysaver", "Экономия заряда", "Battery saver", &["батарея", "аккумулятор", "battery"]),
    p("ms-settings:nightlight", "Ночной свет", "Night light", &["тёплые цвета", "ночной режим", "night mode"]),
    p("ms-settings:developers", "Для разработчиков", "For developers", &["режим разработчика", "developer mode"]),
    p("ms-settings:findmydevice", "Поиск устройства", "Find my device", &["потерянное устройство", "lost device"]),
    p("ms-settings:usb", "USB", "USB", &["юсб", "подключение устройств"]),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn uris_valid_and_unique() {
        assert!(PAGES.len() >= 60);
        let mut seen = HashSet::new();
        for p in PAGES {
            assert!(p.uri.starts_with("ms-settings:"), "{}", p.uri);
            assert!(seen.insert(p.uri), "duplicate {}", p.uri);
        }
    }
}
