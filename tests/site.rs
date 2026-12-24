//! The two pages of the site: the same structure, and nothing from other sites.

const EN: &str = include_str!("../site/index.html");
const RU: &str = include_str!("../site/ru/index.html");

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
    assert!(!include_str!("../site/style.css").contains("//"));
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
fn first_screen_without_the_screenshot_stays_small() {
    let shared = [
        include_str!("../site/style.css"),
        include_str!("../site/nav.js"),
        include_str!("../site/icons.svg"),
        include_str!("../site/wallpaper.svg"),
        include_str!("../assets/logo-small.svg"),
    ];
    let bytes = EN.len().max(RU.len()) + shared.map(str::len).iter().sum::<usize>();
    assert!(bytes <= 30_200, "{bytes} bytes");
}
