//! Frequently used programs: the first-run starter set and half-life ranking.
use crate::config::Usage;
use std::collections::{BTreeMap, HashSet};

/// Starter set, one program per group: the first candidate found in the catalog. A candidate is an
/// exact catalog id (AUMID) or, starting with `\\`, the tail of a lowercased target path.
const STARTER: [&[&str]; 3] = [
    &["Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "\\system32\\windowspowershell\\v1.0\\powershell.exe"],
    &["Microsoft.ScreenSketch_8wekyb3d8bbwe!App", "\\snippingtool.exe"],
    &["Microsoft.Paint_8wekyb3d8bbwe!App", "\\mspaint.exe"],
];

/// First-run usage: each starter program present in `ids` once, launched "now", so any program
/// launched more than once outranks it and it ages out like a real entry.
pub fn starter(ids: &[&str], now_unix: i64) -> BTreeMap<String, Usage> {
    STARTER
        .iter()
        .filter_map(|group| {
            group.iter().find_map(|c| {
                ids.iter().find(|id| if c.starts_with('\\') { id.to_lowercase().ends_with(c) } else { *id == c })
            })
        })
        .map(|id| (id.to_string(), Usage { count: 1.0, last_launch: now_unix }))
        .collect()
}

pub fn score(u: &Usage, now_unix: i64) -> f64 {
    let days = (now_unix - u.last_launch).max(0) as f64 / 86400.0;
    u.count * 0.5f64.powf(days / 30.0)
}

pub fn record_launch(usage: &mut BTreeMap<String, Usage>, id: &str, now_unix: i64) {
    let u = usage.entry(id.to_string()).or_default();
    // Aged first: the new date would make the old launches count as today's.
    u.count = score(u, now_unix) + 1.0;
    u.last_launch = now_unix;
}

pub fn top(
    usage: &BTreeMap<String, Usage>,
    pinned: &HashSet<String>,
    now_unix: i64,
    n: usize,
) -> Vec<String> {
    let mut v: Vec<(&String, f64)> = usage
        .iter()
        .filter(|(id, _)| !pinned.contains(*id))
        .map(|(id, u)| (id, score(u, now_unix)))
        .collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    v.into_iter().take(n).map(|(id, _)| id.clone()).collect()
}

/// The left column's program list: `ranked` (by use) first, then `fallback` ids to fill the free cells,
/// skipping pinned ones and repeats. The layout shows as many as fit.
pub fn fill(mut ranked: Vec<String>, fallback: impl IntoIterator<Item = String>, pinned: &HashSet<String>) -> Vec<String> {
    for id in fallback {
        if !pinned.contains(&id) && !ranked.contains(&id) {
            ranked.push(id);
        }
    }
    ranked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_appends_unseen_unpinned() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let pinned: HashSet<String> = s(&["p"]).into_iter().collect();
        assert_eq!(fill(s(&["a", "b"]), s(&["b", "p", "c"]), &pinned), s(&["a", "b", "c"]));
    }

    const TERM: &str = "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App";
    const PS: &str = "c:\\windows\\system32\\windowspowershell\\v1.0\\powershell.exe";
    const PAINT: &str = "Microsoft.Paint_8wekyb3d8bbwe!App";

    #[test]
    fn starter_prefers_terminal() {
        let m = starter(&[TERM, PS, PAINT], 1000);
        assert_eq!(m.keys().map(String::as_str).collect::<Vec<_>>(), [PAINT, TERM]);
        assert!(m.values().all(|u| *u == Usage { count: 1.0, last_launch: 1000 }));
    }

    #[test]
    fn starter_falls_back_to_powershell() {
        assert_eq!(starter(&[PS, PAINT], 0).keys().map(String::as_str).collect::<Vec<_>>(), [PAINT, PS]);
    }

    #[test]
    fn starter_empty_when_none_present() {
        assert!(starter(&["x"], 0).is_empty());
    }

    #[test]
    fn score_halves_every_30_days() {
        let now = 1_800_000_000;
        let u = Usage {
            count: 8.0,
            last_launch: now - 30 * 86400,
        };
        assert!((score(&u, now) - 4.0).abs() < 1e-9);
        assert!(
            (score(
                &Usage {
                    count: 8.0,
                    last_launch: now + 5
                },
                now
            ) - 8.0)
                .abs()
                < 1e-9
        );
    }

    #[test]
    fn a_launch_does_not_revive_the_old_ones() {
        let (day, mut m) = (86400, BTreeMap::new());
        record_launch(&mut m, "a", 0);
        record_launch(&mut m, "a", 0);
        record_launch(&mut m, "a", 30 * day);
        assert_eq!(m["a"], Usage { count: 2.0, last_launch: 30 * day });
    }

    #[test]
    fn top_excludes_pinned_and_limits() {
        let now = 1_800_000_000;
        let mut m = BTreeMap::new();
        for (id, c) in [("a", 5.0), ("b", 9.0), ("c", 7.0), ("d", 7.0)] {
            m.insert(
                id.to_string(),
                Usage {
                    count: c,
                    last_launch: now,
                },
            );
        }
        let pinned: HashSet<String> = ["b".to_string()].into();
        assert_eq!(top(&m, &pinned, now, 2), vec!["c", "d"]);
        assert_eq!(top(&m, &pinned, now, 10), vec!["c", "d", "a"]);
    }
}
