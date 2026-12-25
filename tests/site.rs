//! The two pages of the site: the same structure, and nothing from other sites.

const EN: &str = include_str!("../site/index.html");
const RU: &str = include_str!("../site/ru/index.html");
const MENU: &str = include_str!("../site/menu.js");
/// Loaded at a press on its button, so it does not count for the first screen.
const NOTES: &str = include_str!("../site/notes.js");

fn values<'a>(page: &'a str, attribute: &str) -> Vec<&'a str> {
    let start = format!(" {attribute}=\"");
    page.split(&start).skip(1).filter_map(|rest| rest.split('"').next()).collect()
}

#[test]
fn both_pages_have_the_same_structure() {
    // The heads differ rightly: each names its own address.
    let [en, ru] = [EN, RU].map(|page| page.split_once("<body>").unwrap().1);
    let ru = ru.replace("\"../", "\"").replace("-ru.png", "-en.png");
    for attribute in ["id", "class", "src"] {
        assert_eq!(values(en, attribute), values(&ru, attribute), "{attribute}");
    }
    // The link to the other language is the one that differs.
    let links = |page| -> Vec<String> {
        values(page, "href").into_iter().filter(|link| !["ru/", ""].contains(link)).map(String::from).collect()
    };
    assert_eq!(links(en), links(&ru));
}

#[test]
fn pages_load_nothing_from_other_sites() {
    for page in [EN, RU] {
        assert!(values(page, "src").iter().all(|src| !src.contains("//")));
        let loads = |tag: &&str| tag.starts_with("use ") || tag.contains("rel=\"stylesheet\"") || tag.contains("rel=\"icon\"");
        let files: Vec<_> = page.split('<').filter(loads).flat_map(|tag| values(tag, "href")).collect();
        assert!(files.len() > 2 && files.iter().all(|file| !file.contains("//")), "{files:?}");
    }
    assert!(!include_str!("../site/style.css").contains("//") && !include_str!("../site/menu.css").contains("//"));
    assert!(!MENU.contains("http") && !NOTES.contains("http"));
    // Nothing that is written on the page of notes is kept.
    assert!(["Storage", "cookie", "indexedDB", "fetch"].iter().all(|word| !NOTES.contains(word)));
}

#[test]
fn taskbar_links_lead_to_a_section() {
    for page in [EN, RU] {
        let ids = values(page, "id");
        let targets: Vec<_> = values(page, "href").into_iter().filter_map(|link| link.strip_prefix('#')).collect();
        assert_eq!(targets, ids);
    }
}

#[test]
fn menu_says_what_the_program_says() {
    let strings = include_str!("../src/ui/strings.rs");
    let pages = include_str!("../src/search/settings_pages.rs");
    let block = |file: &'static str, start: &str, end: &str| file.split_once(start).unwrap().1.split_once(end).unwrap().0.lines().map(str::trim).filter(|line| !line.is_empty());
    let texts: Vec<_> = block(MENU, "const T = {", "};").chain(block(NOTES, "const T = {", "};")).collect();
    assert!(texts.len() > 40);
    for line in texts {
        let (name, pair) = line.strip_suffix("],").unwrap().split_once(": [").unwrap();
        assert!(strings.contains(&format!("pub const {name}: Text = Text({pair});")), "{line}");
    }
    let settings: Vec<_> = block(MENU, "const PAGES = [", "];").collect();
    assert!(settings.len() > 10);
    for line in settings {
        let pair = line.strip_prefix('[').unwrap().strip_suffix("],").unwrap();
        assert!(pages.contains(&format!("\", {pair}, &[")), "{line}");
    }
    for name in ["DOCUMENTS", "DOWNLOADS", "PICTURES", "VIDEOS", "MUSIC"] {
        let pair = strings.split_once(&format!("pub const {name}: Text = Text(")).unwrap().1.split_once(')').unwrap().0;
        assert!(MENU.contains(&format!(", {pair},")), "{pair}");
    }
}

#[test]
fn copy_of_the_menu_brings_no_notifications() {
    for text in [MENU, NOTES, include_str!("../site/menu.css"), EN, RU] {
        assert!(!text.contains("toast") && !text.contains("role=\"status\""));
    }
}

#[test]
fn ocean_moves_only_with_its_button() {
    let css = include_str!("../site/style.css").replace("\r\n", "\n");
    let start = "@media (forced-colors: none) and (min-width: 79.01rem) and (min-aspect-ratio: 5/4) {\n";
    let block = css.split_once(start).unwrap().1.split_once("\n}").unwrap().0;
    assert!(block.contains("  .ocean .still { display: grid; }") && css.contains("\n.still, .water { display: none; }"));
    assert!(!css.contains("animation:"));
    // The script moves something only while the button is shown, and shows it only after everything has loaded
    let ocean = include_str!("../site/ocean.js");
    assert!(ocean.contains("const moves = () => getComputedStyle(still).display !== \"none\", goes = () => moves() && !root.matches(\".paused\");"));
    assert!(ocean.rfind("await ").unwrap() < ocean.find("classList.add(\"ocean\")").unwrap());
    for page in [EN, RU] {
        assert!(page.contains("<button class=\"still\">") && page.contains("ocean.js\" type=\"module\"></script>"));
    }
}

#[test]
fn first_screen_stays_small() {
    let shared = [
        include_str!("../site/style.css"),
        include_str!("../site/menu.css"),
        include_str!("../site/nav.js"),
        include_str!("../site/ocean.js"),
        MENU,
        include_str!("../site/menu.svg"),
        include_str!("../site/icons.svg"),
        include_str!("../site/wallpaper.svg"),
        include_str!("../site/fish.svg"),
        include_str!("../assets/logo-small.svg"),
        include_str!("../assets/screenshots/avatar.svg"),
    ];
    // As it is published: without the line ends that Git adds on Windows.
    let size = |text: &str| text.len() - text.matches('\r').count();
    let bytes = size(EN).max(size(RU)) + shared.map(size).iter().sum::<usize>();
    assert!(bytes <= 105_000, "{bytes} bytes");
    // The picture stands in for the menu only where scripts are off.
    for page in [EN, RU] {
        assert!(page.contains("<div class=\"menu\"><noscript><img "));
    }
}

#[test]
fn every_bubble_of_the_drawing_can_pop() {
    // ocean.js finds them by exactly this pattern, and takes the last two for those beside the big fish
    let sheet = include_str!("../site/fish.svg");
    assert!(include_str!("../site/ocean.js").contains(r##"/#b" transform="translate\((\d+) (\d+)\)scale\(([.\d]+)/g"##));
    let number = |text: &str| text.chars().all(|c| c.is_ascii_digit());
    let found = sheet.split("#b\" transform=\"translate(").skip(1).filter(|rest| {
        let (place, rest) = rest.split_once(")scale(").unwrap();
        place.split(' ').count() == 2 && place.split(' ').all(number) && rest.split_once(')').unwrap().0.parse::<f32>().is_ok()
    });
    assert_eq!((found.count(), sheet.matches("href=\"#b\"").count()), (12, 12));
}
