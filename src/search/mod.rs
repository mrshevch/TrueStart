//! Search index over apps and Settings pages with tiered matching.

pub mod settings_pages;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum EntryKind {
    App,
    Setting,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub keywords: Vec<String>,
    pub kind: EntryKind,
    pub id: String,
    pub freq: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Tier {
    Exact,
    Prefix,
    WordPrefix,
    Acronym,
    Substring,
}

/// Lowercase, with "ё" as "е": people type either. Names and queries both go through here.
fn fold(s: &str) -> String {
    s.to_lowercase().replace('ё', "е")
}

/// The same keys on the US and the Russian layout, unshifted.
const EN: &str = "`qwertyuiop[]asdfghjkl;'zxcvbnm,.";
const RU: &str = "ёйцукенгшщзхъфывапролджэячсмитьбю";

/// A lowercase query as if typed on the other layout: "зф" <-> "pa".
fn swap_layout(q: &str) -> String {
    q.chars()
        .map(|c| EN.chars().zip(RU.chars()).find_map(|(e, r)| if c == e { Some(r) } else { (c == r).then_some(e) }).unwrap_or(c))
        .collect()
}

fn words(lc: &str) -> impl Iterator<Item = &str> {
    lc.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}

fn acronym(lc: &str) -> String {
    words(lc).filter_map(|w| w.chars().next()).collect()
}

/// Every word of `qs` is a prefix of a distinct word of `name` (the first 64 words; backtracking, no allocation).
fn words_match(mut qs: std::str::SplitWhitespace, name: &str, used: u64) -> bool {
    let Some(q) = qs.next() else { return true };
    words(name)
        .take(64)
        .enumerate()
        .any(|(i, w)| used >> i & 1 == 0 && w.starts_with(q) && words_match(qs.clone(), name, used | 1 << i))
}

/// `name_lc`, `acr` and `q` must already be folded.
fn tier_lc(name_lc: &str, acr: &str, q: &str) -> Option<Tier> {
    if name_lc == q {
        Some(Tier::Exact)
    } else if name_lc.starts_with(q) {
        Some(Tier::Prefix)
    } else if words(name_lc).skip(1).any(|w| w.starts_with(q))
        || (q.contains(char::is_whitespace) && words_match(q.split_whitespace(), name_lc, 0))
    {
        Some(Tier::WordPrefix)
    } else if q.chars().count() >= 2 && acr.starts_with(q) {
        Some(Tier::Acronym)
    } else if name_lc.contains(q) {
        Some(Tier::Substring)
    } else {
        None
    }
}

struct Folded {
    name: String,
    acr: String,
}

impl Folded {
    fn new(s: &str) -> Self {
        let name = fold(s);
        let acr = acronym(&name);
        Folded { name, acr }
    }
}

/// Entries plus precomputed folded names, keywords and acronyms.
#[derive(Default)]
pub struct Index {
    entries: Vec<Entry>,
    /// Per entry: name first, then keywords.
    folded: Vec<Vec<Folded>>,
}

impl Index {
    pub fn new(entries: Vec<Entry>) -> Self {
        let folded = entries
            .iter()
            .map(|e| {
                std::iter::once(e.name.as_str())
                    .chain(e.keywords.iter().map(String::as_str))
                    .map(Folded::new)
                    .collect()
            })
            .collect();
        Index { entries, folded }
    }

    pub fn query(&self, q: &str, limit: usize) -> Vec<&Entry> {
        let q = q.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        // Swapped before folding: "ё" and "е" are different keys.
        let (q, swapped) = (fold(&q), fold(&swap_layout(&q)));
        // The bool: found only through the other layout, so it ranks after the same tier as typed.
        let mut hits: Vec<((Tier, bool), usize)> = self
            .folded
            .iter()
            .enumerate()
            .filter_map(|(i, fs)| {
                fs.iter()
                    .flat_map(|f| [(&q, false), (&swapped, true)].into_iter().filter_map(|(q, s)| Some((tier_lc(&f.name, &f.acr, q)?, s))))
                    .min()
                    .map(|t| (t, i))
            })
            .collect();
        hits.sort_by(|&(ta, a), &(tb, b)| {
            let (ea, eb) = (&self.entries[a], &self.entries[b]);
            ta.cmp(&tb)
                .then(ea.kind.cmp(&eb.kind))
                .then(eb.freq.total_cmp(&ea.freq))
                .then_with(|| self.folded[a][0].name.cmp(&self.folded[b][0].name))
        });
        hits.into_iter()
            .take(limit)
            .map(|(_, i)| &self.entries[i])
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tier(name: &str, query: &str) -> Option<Tier> {
        let name = fold(name);
        tier_lc(&name, &acronym(&name), &fold(query.trim()))
    }

    fn e(name: &str, kw: &[&str], kind: EntryKind, freq: f64) -> Entry {
        Entry {
            name: name.into(),
            keywords: kw.iter().map(|s| s.to_string()).collect(),
            kind,
            id: name.into(),
            freq,
        }
    }

    #[test]
    fn tiers() {
        assert_eq!(tier("Steam", "steam"), Some(Tier::Exact));
        assert_eq!(tier("Steam", "ste"), Some(Tier::Prefix));
        assert_eq!(tier("Virtual Desktop", "desk"), Some(Tier::WordPrefix));
        assert_eq!(tier("Virtual Desktop", "vd"), Some(Tier::Acronym));
        assert_eq!(tier("Notepad", "pad"), Some(Tier::Substring));
        assert_eq!(tier("Steam", "xyz"), None);
    }

    #[test]
    fn multi_word_query_matches() {
        assert_eq!(tier("Virtual Desktop", "vir desk"), Some(Tier::WordPrefix));
        assert_eq!(tier("Virtual Desktop", "desk vir"), Some(Tier::WordPrefix));
        // Words must match distinct name words, with backtracking.
        assert_eq!(tier("Ab Ac", "a ab"), Some(Tier::WordPrefix));
        assert_eq!(tier("Virtual Desktop", "vir vir"), None);
        assert_eq!(tier("Virtual Desktop", "vir xyz"), None);
        let idx = Index::new(vec![e("Virtual Desktop", &[], EntryKind::App, 0.0)]);
        assert_eq!(idx.query("vir desk", 10).len(), 1);
    }

    #[test]
    fn cyrillic_case_insensitive() {
        assert_eq!(tier("Параметры", "пара"), Some(Tier::Prefix));
        assert_eq!(tier("Вирт Диск", "ВД"), Some(Tier::Acronym));
    }

    #[test]
    fn yo_equals_ye() {
        let idx = Index::new(vec![e("Учётные записи", &["ёлка"], EntryKind::Setting, 0.0)]);
        // The last one is "ёлка" typed on the English layout.
        for q in ["учетные", "УЧЁТНЫЕ", "елка", "ёлка", "`krf"] {
            assert_eq!(idx.query(q, 10).len(), 1, "{q}");
        }
    }

    #[test]
    fn apps_before_settings_same_tier() {
        let idx = Index::new(vec![
            e("Display", &[], EntryKind::Setting, 100.0),
            e("Display Fusion", &[], EntryKind::App, 0.0),
        ]);
        let r = idx.query("disp", 10);
        assert_eq!(r[0].name, "Display Fusion");
        assert_eq!(r[1].name, "Display");
    }

    #[test]
    fn freq_breaks_ties() {
        let idx = Index::new(vec![
            e("Alpha A", &[], EntryKind::App, 1.0),
            e("Alpha B", &[], EntryKind::App, 5.0),
        ]);
        let r = idx.query("alpha", 10);
        assert_eq!(r[0].name, "Alpha B");
    }

    #[test]
    fn keyword_match() {
        let idx = Index::new(vec![e("Экран", &["display"], EntryKind::Setting, 0.0)]);
        assert_eq!(idx.query("disp", 10).len(), 1);
    }

    #[test]
    fn limit_respected() {
        let idx = Index::new(
            (0..30)
                .map(|i| e(&format!("App{i}"), &[], EntryKind::App, 0.0))
                .collect(),
        );
        assert_eq!(idx.query("app", 10).len(), 10);
    }

    #[test]
    fn wrong_layout_finds_the_same() {
        let idx = Index::new(vec![
            e("Paint", &[], EntryKind::App, 9.0),
            e("Звук", &["sound"], EntryKind::Setting, 0.0),
        ]);
        let names = |q| idx.query(q, 10).into_iter().map(|e| e.name.as_str()).collect::<Vec<_>>();
        assert_eq!(names("зф"), ["Paint"]);
        assert_eq!(names("ЗФШТЕ"), ["Paint"]);
        assert_eq!(names("pder"), ["Звук"]);
        // As typed comes first within a tier.
        assert_eq!(names("з"), ["Звук", "Paint"]);
        assert_eq!(names("p"), ["Paint", "Звук"]);
    }

    #[test]
    fn empty_query_returns_nothing() {
        let idx = Index::new(vec![e("App", &[], EntryKind::App, 0.0)]);
        assert!(idx.query("", 10).is_empty());
        assert!(idx.query("   ", 10).is_empty());
    }
}
