//! Works out what a sync has to do, without doing any of it.
use super::{select::Wanted, store::Recorded, Entry};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    New,
    /// Copied before, but no longer whole on the device.
    Missing,
    /// Whole, but in the folder chosen before.
    Moved,
    /// The track, its tags, its cover or the chosen format changed.
    Changed,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Copy {
    /// Position in the wanted tracks.
    pub index: usize,
    pub path: String,
    pub reason: Reason,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// New music first, so it is on the device before anything slower happens.
    pub copy: Vec<Copy>,
    /// Files Selecta copied that no source asks for any more, or that moved to another name.
    pub remove: Vec<Recorded>,
    pub keep: usize,
    /// Where each track is after the sync.
    pub paths: HashMap<i64, String>,
    /// Tracks to copy whose music folder is unavailable now. What the device has of them stays.
    pub unavailable: usize,
}

/// Names that only differ by case are the same file on a phone.
pub fn key(path: &str) -> String {
    path.to_lowercase()
}

/// True, without case, for `base.ext` and `base (2).ext`, the names a track can have been given.
fn named(path: &str, base: &str, extension: &str) -> bool {
    key(path)
        .strip_prefix(&key(base))
        .and_then(|rest| rest.strip_suffix(extension)?.strip_suffix('.'))
        .is_some_and(|number| {
            number.is_empty()
                || number
                    .strip_prefix(" (")
                    .and_then(|n| n.strip_suffix(')'))
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
}

pub fn compare(wanted: &[Wanted], recorded: &[Recorded], present: &[Entry]) -> Plan {
    let sizes: HashMap<String, u64> = present.iter().map(|e| (key(&e.path), e.size)).collect();
    let mut records: HashMap<i64, Vec<&Recorded>> = HashMap::new();
    for r in recorded {
        records.entry(r.track).or_default().push(r);
    }
    // Includes files Selecta did not copy: those names are not free.
    let mut taken: HashSet<String> = sizes.keys().cloned().collect();
    taken.extend(recorded.iter().map(|r| key(&r.path)));
    let mut plan = Plan::default();
    let mut stays: HashSet<&str> = HashSet::new();
    for (index, w) in wanted.iter().enumerate() {
        let known = records.get(&w.id).map_or(&[][..], Vec::as_slice);
        let whole = |r: &&&Recorded| r.size > 0 && sizes.get(&key(&r.path)) == Some(&r.size);
        let same = |r: &&&Recorded| r.stamp == w.stamp && whole(r);
        // With the same stamp, only the chosen folder can make the path another one.
        let here = |r: &&&Recorded| named(&r.path, &w.base, &w.extension);
        if let Some(r) = known.iter().find(|r| same(r) && here(r)) {
            stays.insert(&r.path);
            plan.keep += 1;
            plan.paths.insert(w.id, r.path.clone());
            continue;
        }
        if !w.online {
            stays.extend(known.iter().map(|r| r.path.as_str()));
            plan.unavailable += 1;
            if let Some(r) = known.iter().find(whole) {
                plan.paths.insert(w.id, r.path.clone());
            }
            continue;
        }
        let reusable = known
            .iter()
            .find(|r| named(&r.path, &w.base, &w.extension))
            .copied();
        let reason = match known {
            [] => Reason::New,
            _ if known.iter().any(|r| same(&r)) => Reason::Moved,
            _ if known.iter().any(|r| r.stamp == w.stamp) => Reason::Missing,
            _ => Reason::Changed,
        };
        let path = if let Some(r) = reusable {
            stays.insert(&r.path);
            r.path.clone()
        } else {
            let free = |n: u32| {
                let path = match n {
                    1 => format!("{}.{}", w.base, w.extension),
                    n => format!("{} ({n}).{}", w.base, w.extension),
                };
                (!taken.contains(&key(&path))).then_some(path)
            };
            (1..).find_map(free).expect("some number is free")
        };
        taken.insert(key(&path));
        plan.paths.insert(w.id, path.clone());
        plan.copy.push(Copy {
            index,
            path,
            reason,
        });
    }
    let later = [Reason::Moved, Reason::Changed];
    let order = |c: &Copy| (later.contains(&c.reason), key(&c.path));
    plan.copy.sort_by_cached_key(order);
    plan.remove = recorded
        .iter()
        .filter(|r| !stays.contains(r.path.as_str()))
        .cloned()
        .collect();
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wanted(id: i64, base: &str, stamp: &str) -> Wanted {
        Wanted {
            id,
            online: true,
            encoding: None,
            lossless: true,
            cue: false,
            base: base.into(),
            extension: "opus".into(),
            stamp: stamp.into(),
            estimate: 1,
            duration: 1.,
            tags: super::super::select::Tags::default(),
            art: None,
        }
    }
    fn recorded(track: i64, path: &str, stamp: &str, size: u64) -> Recorded {
        Recorded {
            path: path.into(),
            track,
            stamp: stamp.into(),
            size,
        }
    }
    fn entry(path: &str, size: u64) -> Entry {
        Entry {
            path: path.into(),
            size,
        }
    }
    fn copies(plan: &Plan) -> Vec<(&str, Reason)> {
        plan.copy
            .iter()
            .map(|c| (c.path.as_str(), c.reason))
            .collect()
    }

    #[test]
    fn adds_keeps_replaces_and_removes() {
        let plan = compare(
            &[
                wanted(1, "a/kept", "s"),
                wanted(2, "a/changed", "new"),
                wanted(3, "a/new", "s"),
                wanted(4, "a/deleted on the phone", "s"),
                wanted(5, "a/half copied", "s"),
                wanted(6, "b/renamed", "new"),
            ],
            &[
                recorded(1, "a/kept.opus", "s", 10),
                recorded(2, "a/changed.opus", "old", 10),
                recorded(4, "a/deleted on the phone.opus", "s", 10),
                recorded(5, "a/half copied.opus", "s", 0),
                recorded(6, "a/old name.opus", "old", 10),
                recorded(7, "a/gone.opus", "s", 10),
            ],
            &[
                entry("a/kept.opus", 10),
                entry("a/changed.opus", 10),
                entry("a/half copied.opus", 4),
                entry("a/old name.opus", 10),
                entry("a/gone.opus", 10),
                entry("mine/not selecta.mp3", 10),
            ],
        );
        assert_eq!(
            copies(&plan),
            [
                ("a/deleted on the phone.opus", Reason::Missing),
                ("a/half copied.opus", Reason::Missing),
                ("a/new.opus", Reason::New),
                ("a/changed.opus", Reason::Changed),
                ("b/renamed.opus", Reason::Changed),
            ]
        );
        let removed: Vec<_> = plan.remove.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(removed, ["a/old name.opus", "a/gone.opus"]);
        assert_eq!((plan.keep, plan.unavailable), (1, 0));
    }

    #[test]
    fn another_folder_moves_what_is_whole() {
        let plan = compare(
            &[
                wanted(1, "new/a/b/1", "s"),
                wanted(2, "new/a/b/2", "s"),
                wanted(3, "new/a/b/3", "s"),
            ],
            &[
                recorded(1, "old/a/b/1.opus", "s", 10),
                recorded(2, "old/a/b/2.opus", "s", 10),
                recorded(3, "new/a/b/3.opus", "s", 10),
            ],
            &[entry("old/a/b/1.opus", 10), entry("new/a/b/3.opus", 10)],
        );
        assert_eq!(
            copies(&plan),
            [
                ("new/a/b/2.opus", Reason::Missing),
                ("new/a/b/1.opus", Reason::Moved),
            ]
        );
        assert_eq!((plan.keep, plan.remove.len()), (1, 2));
    }

    #[test]
    fn a_name_that_only_changes_case_gets_no_number() {
        let plan = compare(
            &[wanted(1, "a/Song", "new")],
            &[recorded(1, "a/song.opus", "old", 10)],
            &[entry("a/song.opus", 10)],
        );
        assert_eq!(copies(&plan), [("a/song.opus", Reason::Changed)]);
        assert!(plan.remove.is_empty());
    }

    #[test]
    fn names_never_clash_and_stay_put() {
        // A file that is not Selecta's, and a name that only differs by case.
        let first = compare(
            &[wanted(1, "a/Song", "s"), wanted(2, "a/song", "s")],
            &[],
            &[entry("A/SONG.opus", 5)],
        );
        assert_eq!(
            copies(&first),
            [
                ("a/Song (2).opus", Reason::New),
                ("a/song (3).opus", Reason::New)
            ]
        );
        assert!(first.remove.is_empty());
        // The second keeps its number when the first is no longer wanted, and when it changes.
        let on_device = [
            recorded(1, "a/Song (2).opus", "s", 7),
            recorded(2, "a/song (3).opus", "s", 8),
        ];
        let present = [entry("a/Song (2).opus", 7), entry("a/song (3).opus", 8)];
        let next = compare(&[wanted(2, "a/song", "s")], &on_device, &present);
        assert_eq!((next.keep, next.copy.len(), next.remove.len()), (1, 0, 1));
        let changed = compare(&[wanted(2, "a/song", "t")], &on_device, &present);
        assert_eq!(copies(&changed), [("a/song (3).opus", Reason::Changed)]);
        // "Song (Live)" is another song, not a numbered "Song".
        assert!(!named("a/Song (Live).opus", "a/Song", "opus"));
    }

    #[test]
    fn an_unavailable_music_folder_removes_nothing() {
        let mut gone = wanted(1, "a/one", "new stamp");
        gone.online = false;
        let mut new = wanted(2, "a/two", "s");
        new.online = false;
        let plan = compare(
            &[gone, new],
            &[recorded(1, "a/one.opus", "s", 5)],
            &[entry("a/one.opus", 5)],
        );
        assert!(plan.copy.is_empty() && plan.remove.is_empty());
        assert_eq!(plan.unavailable, 2);
    }
}
