//! The two pages of the site: the same structure, and nothing from other sites.

const EN: &str = include_str!("../site/index.html");
const RU: &str = include_str!("../site/ru/index.html");
const MENU: &str = include_str!("../site/menu.js");
/// Not counted for the first screen: they are loaded at the first letter, and at the first touch of the pointer or a key.
const SEARCH: &str = include_str!("../site/search.js");
const LIGHT: &str = include_str!("../site/light.js");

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
    assert!([MENU, SEARCH, LIGHT].iter().all(|file| !file.contains("http")));
}

#[test]
fn taskbar_links_lead_to_a_section() {
    for page in [EN, RU] {
        let ids = values(page, "id");
        let targets: Vec<_> = values(page, "href").into_iter().filter_map(|link| link.strip_prefix('#')).collect();
        assert_eq!(targets, ids);
    }
}

/// light.js lights each of the four in the colour of its drawing, and finds that colour by the name.
#[test]
fn sections_in_the_taskbar_have_a_coloured_drawing() {
    for page in [EN, RU] {
        let bar = page.split_once("</nav>").unwrap().0;
        let drawings: Vec<_> = bar.split("menu.svg#i-").skip(1).filter_map(|rest| rest.split('"').next()).collect();
        assert_eq!(drawings.len(), 4);
        assert!(drawings.iter().all(|name| LIGHT.contains(&format!(" {name}: \"")) && include_str!("../site/menu.svg").contains(&format!("id=\"i-{name}\""))), "{drawings:?}");
    }
}

#[test]
fn menu_says_what_the_program_says() {
    let strings = include_str!("../src/ui/strings.rs");
    let pages = include_str!("../src/search/settings_pages.rs");
    let block = |file: &'static str, start: &str, end: &str| file.split_once(start).unwrap().1.split_once(end).unwrap().0.lines().map(str::trim).filter(|line| !line.is_empty());
    let texts: Vec<_> = block(MENU, "const T = {", "};").collect();
    assert!(texts.len() > 40);
    for line in texts {
        let (name, pair) = line.strip_suffix("],").unwrap().split_once(": [").unwrap();
        assert!(strings.contains(&format!("pub const {name}: Text = Text({pair});")), "{line}");
    }
    let settings: Vec<_> = block(SEARCH, "const PAGES = [", "];").collect();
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
    for text in [MENU, SEARCH, LIGHT, include_str!("../site/menu.css"), EN, RU] {
        assert!(!text.contains("toast") && !text.contains("role=\"status\""));
    }
}

/// They are an experiment of the program (docs/architecture.md); a page that names them says one can use them at once.
#[test]
fn site_does_not_mention_the_notes() {
    for text in [EN, RU, MENU, SEARCH, LIGHT] {
        assert!(["Notes", "to-do", "notes.js", "Заметки", "аметк"].iter().all(|word| !text.contains(word)));
    }
}

#[test]
fn white_text_is_readable_on_the_light_of_every_drawing() {
    let hues: Vec<_> = LIGHT.split_once("const colours = {").unwrap().1.split_once("};").unwrap().0.split('"').collect();
    let hues: Vec<(&str, &str)> = hues.as_chunks::<2>().0.iter().map(|c| (c[0].trim_matches(|c: char| !c.is_alphabetic()), c[1])).collect();
    for (name, hue) in &hues {
        let light = |v: &str| {
            let v = v.parse::<f32>().unwrap() / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        let [r, g, b] = hue.split(' ').map(light).collect::<Vec<_>>()[..] else { panic!("{name}") };
        assert!(1.05 / (0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05) >= 4.5, "{name}");
    }
    // The coloured drawings stand first in the file, the page of a file is part of others; the lines follow from the lock on
    let sheet = include_str!("../site/menu.svg").split_once("id=\"i-lock\"").unwrap().0;
    let drawn: Vec<_> = sheet.split(" id=\"i-").skip(1).map(|rest| rest.split('"').next().unwrap()).filter(|name| !["dir", "page"].contains(name)).collect();
    assert!(drawn.len() > 30);
    for name in drawn {
        assert!(hues.iter().any(|(n, _)| *n == name), "{name}");
    }
}

#[test]
fn tray_menu_switches_the_look() {
    let menu = MENU.split_once("const settings =").unwrap().1;
    let at = |key: &str| menu.find(&format!("text: {key}, ")).unwrap();
    assert!(at("T.TRAY_LIGHT") < at("T.RENDERING") && at("T.RENDERING") < at("T.TRAY_SIMPLE"));
    // The new look comes first
    assert!(MENU.contains("page.classList.add(\"lit\");"));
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
