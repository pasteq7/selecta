//! What typed text finds: every word must appear somewhere in the searched text, in any order,
//! with case and accents ignored. `library_tracks.search_text` is stored through [`normalize`],
//! so changing what that returns needs a new `schema::migrate` step that calls [`rebuild`].
use super::*;
use rusqlite::types::Value;
use unicode_normalization::char::is_combining_mark;

/// Text as search compares it: [`fold`], without the accents of Latin and Greek letters, with
/// letters such as ø and ß spelled the way people type them, and with straight quotes.
/// Marks that make another letter in other scripts stay: が is not か, and й is not и.
pub(super) fn normalize(s: &str) -> String {
    let folded = fold(s);
    if folded.is_ascii() {
        return folded;
    }
    let mut base = ' ';
    let mut out = String::with_capacity(folded.len());
    for c in folded.nfd() {
        if is_combining_mark(c) {
            let accent = match base {
                // ё is usually typed as е.
                'е' => c == '\u{308}',
                // Latin and Greek end at U+03FF; their accented letters are decomposed here.
                _ => base < '\u{400}' && ('\u{300}'..='\u{36f}').contains(&c),
            };
            if !accent {
                out.push(c);
            }
            continue;
        }
        base = c;
        match c {
            'ß' => out.push_str("ss"),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            'þ' => out.push_str("th"),
            'ø' => out.push('o'),
            'đ' | 'ð' => out.push('d'),
            'ł' => out.push('l'),
            'ħ' => out.push('h'),
            'ı' => out.push('i'),
            'ς' => out.push('σ'),
            '‘' | '’' => out.push('\''),
            '“' | '”' => out.push('"'),
            _ => out.push(c),
        }
    }
    out.nfc().collect()
}

/// The words to look for. One that is part of another is left out: it would add nothing.
pub(super) fn words(search: &str) -> Vec<String> {
    let search = normalize(search);
    let mut words: Vec<&str> = search.split_whitespace().collect();
    words.sort_by_key(|w| std::cmp::Reverse(w.len()));
    let mut kept: Vec<String> = Vec::new();
    for word in words {
        if !kept.iter().any(|k| k.contains(word)) {
            kept.push(word.to_owned());
        }
    }
    kept
}

/// Adds the SQL conditions on `library_tracks t` that keep the tracks with every word.
pub(super) fn narrow(search: &str, clauses: &mut Vec<String>, values: &mut Vec<Value>) {
    // The index holds runs of three characters, so it finds any longer word exactly where it
    // is, mid-word too. Shorter ones are looked for in the text itself.
    let (indexed, short): (Vec<_>, Vec<_>) = words(search)
        .into_iter()
        .partition(|w| w.chars().count() >= 3);
    if !indexed.is_empty() {
        clauses.push("t.id IN(SELECT rowid FROM track_search WHERE track_search MATCH ?)".into());
        let quoted: Vec<_> = indexed
            .iter()
            .map(|w| format!("\"{}\"", w.replace('"', "\"\"")))
            .collect();
        values.push(quoted.join(" AND ").into());
    }
    for word in short {
        clauses.push("instr(t.search_text,?)>0".into());
        values.push(word.into());
    }
}

/// Whether two letters side by side belong to one word. Scripts written without spaces, and
/// Korean with its endings, do not show where a word stops.
fn joined(a: char, b: char) -> bool {
    let spaced = |c: char| {
        c.is_alphanumeric()
            && !matches!(u32::from(c),
                0x0E00..=0x0EFF | 0x1000..=0x109F | 0x1100..=0x11FF | 0x1780..=0x17FF
                | 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF)
    };
    spaced(a) && spaced(b)
}
/// Whether the text has the phrase as whole words: "live" is not in "Oliver". Both normalized.
fn mentions(text: &str, phrase: &str) -> bool {
    text.match_indices(phrase).any(|(at, _)| {
        let before = text[..at].chars().next_back().zip(phrase.chars().next());
        let after = phrase
            .chars()
            .next_back()
            .zip(text[at + phrase.len()..].chars().next());
        ![before, after]
            .into_iter()
            .flatten()
            .any(|(a, b)| joined(a, b))
    })
}
/// The tracks with any of these words or phrases in their title, artist or album. Only there:
/// nobody sees why a track is gone when its folder or its notes hold the word.
pub(super) fn mentioning(db: &Connection, phrases: &[String]) -> Result<Vec<i64>> {
    let line = |s: &str| {
        normalize(s)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut ids = std::collections::BTreeSet::new();
    for phrase in phrases {
        let phrase = line(phrase);
        if phrase.is_empty() {
            continue;
        }
        let mut clauses = vec!["t.removed=0".to_owned()];
        let mut values = Vec::new();
        narrow(&phrase, &mut clauses, &mut values);
        let mut read = db
            .prepare(&format!(
                "SELECT t.id,t.title,t.artist,t.album FROM library_tracks t WHERE {}",
                clauses.join(" AND ")
            ))
            .map_err(err)?;
        let mut rows = read
            .query(rusqlite::params_from_iter(values))
            .map_err(err)?;
        while let Some(row) = rows.next().map_err(err)? {
            for field in 1..4 {
                let text: String = row.get(field).map_err(err)?;
                if mentions(&line(&text), &phrase) {
                    ids.insert(row.get(0).map_err(err)?);
                    break;
                }
            }
        }
    }
    Ok(ids.into_iter().collect())
}

/// Brings every stored `search_text` up to what [`normalize`] returns now. Normalizing the old
/// text gives the same result as normalizing its source again, tags and notes included.
pub(super) fn rebuild(db: &Connection) -> Result<()> {
    let mut read = db
        .prepare("SELECT id,search_text FROM library_tracks")
        .map_err(err)?;
    let stale = read
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
        .map_err(err)?
        .filter_map(|row| {
            row.map(|(id, old)| {
                let new = normalize(&old);
                (new != old).then_some((id, new))
            })
            .transpose()
        })
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(err)?;
    let mut write = db
        .prepare("UPDATE library_tracks SET search_text=?1 WHERE id=?2")
        .map_err(err)?;
    for (id, text) in stale {
        write.execute(params![text, id]).map_err(err)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRACKS: [(&str, &str, &str); 12] = [
        ("Real Life", "The Marías", "Superclean"),
        ("DESPECHÁ", "Rosalía", "MOTOMAMI"),
        ("Motomami", "Someone Else", "Real Covers"),
        ("ガラスの部屋", "東京事変", "教育"),
        ("カラス", "Crow", "Birds"),
        ("봄날", "방탄소년단", "Wings"),
        ("Чёрный кофе", "Мой", "Ночь"),
        ("Happy Up Here", "Röyksopp", "Junior"),
        ("Straße", "Mø", "Cœur"),
        ("\"Heroes\"", "David Bowie", "Best 50%_off"),
        ("Don’t Stop", "Fleetwood Mac", "Rumours"),
        ("Οδυσσεύς", "Άλκηστις", "Μουσική"),
    ];

    fn library(name: &str) -> (Arc<Library>, PathBuf) {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../.local/tests/search-{name}-{}-{}",
            std::process::id(),
            now()
        ));
        let lib = Library::new(&dir).unwrap();
        let db = lib.connect().unwrap();
        db.execute_batch(
            "INSERT INTO roots(id,path,path_key,label,status) VALUES(1,'r','r','r','ok');
             INSERT INTO folders(id,root_id,relative,path_key,name) VALUES(1,1,'','','f');",
        )
        .unwrap();
        for (id, (title, artist, album)) in (1..).zip(TRACKS) {
            let text = normalize(&format!("{title}\n{artist}\n{album}"));
            db.execute("INSERT INTO library_tracks(id,root_id,folder_id,relative,path_key,folder_key,size,mtime,created,title,artist,album,album_artist,genre,format,metadata_status,album_key,edition,title_sort,artist_sort,album_sort,genre_sort,search_text,seen) VALUES(?1,1,1,?1,?1,'',0,'','',?2,?3,?4,?3,?3,'wav','ok',json_array(1,'',?3,?4,0,''),'',?5,?6,?7,?6,?8,1)", params![id, title, artist, album, fold(title), fold(artist), fold(album), text]).unwrap();
        }
        drop(db);
        (lib, dir)
    }
    fn find(lib: &Library, search: &str) -> Vec<i64> {
        let mut request = query::Request::default();
        request.filter.search = search.into();
        let mut ids = query::resolve(lib, &request).unwrap();
        ids.sort();
        ids
    }

    #[test]
    fn every_word_is_needed_in_any_order_and_any_field() {
        let (lib, dir) = library("words");
        for search in [
            "marías real life",
            "life real marias",
            "  superclean   MARIAS ",
            "ria lif",
            "re ma li",
        ] {
            assert_eq!(find(&lib, search), [1], "{search:?}");
        }
        assert_eq!(find(&lib, "real"), [1, 3]);
        assert_eq!(find(&lib, "motomami"), [2, 3], "title or album");
        assert!(find(&lib, "marias real covers").is_empty());
        assert!(find(&lib, "real zz").is_empty(), "short words count too");
        assert_eq!(find(&lib, "   ").len(), TRACKS.len());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn accents_and_case_are_ignored_on_both_sides() {
        let (lib, dir) = library("accents");
        for (search, id) in [
            ("marias", 1),
            ("MARÍAS", 1),
            ("mari\u{301}as", 1),
            ("rosalia", 2),
            ("Rosalía", 2),
            ("despecha", 2),
            ("royksopp", 8),
            ("Röyksopp", 8),
            ("strasse coeur", 9),
            ("STRASSE mø", 9),
            ("мой черный", 7),
            ("чёрный", 7),
            ("οδυσσευς αλκηστισ", 12),
            ("ΟΔΥΣΣΕΎΣ", 12),
        ] {
            assert_eq!(find(&lib, search), [id], "{search:?}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn words_to_leave_out_are_whole_and_in_the_names() {
        let (lib, dir) = library("without");
        let db = lib.connect().unwrap();
        let found = |phrases: &[&str]| {
            let phrases: Vec<String> = phrases.iter().map(|p| (*p).to_owned()).collect();
            mentioning(&db, &phrases).unwrap()
        };
        assert_eq!(found(&["real"]), [1, 3], "title or album");
        assert!(found(&["rea"]).is_empty(), "part of a word");
        assert!(found(&["eal"]).is_empty());
        assert_eq!(found(&["MARIAS", "bowie"]), [1, 10], "any of them");
        assert_eq!(found(&["real  life"]), [1], "a phrase in its order");
        assert!(found(&["life real"]).is_empty());
        assert!(found(&["life the"]).is_empty(), "not across fields");
        assert_eq!(found(&["up"]), [8], "short words");
        assert_eq!(found(&["heroes"]), [10], "punctuation ends a word");
        assert_eq!(found(&["事変"]), [4], "no spaces to go by");
        assert!(found(&["", "  "]).is_empty());
        db.execute(
            "UPDATE library_tracks SET search_text=search_text||' live/x.flac' WHERE id=1",
            [],
        )
        .unwrap();
        assert!(found(&["live"]).is_empty(), "not the folder");
        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn other_scripts_keep_their_letters() {
        let (lib, dir) = library("scripts");
        assert_eq!(find(&lib, "ガラス"), [4], "ガ is not カ");
        assert_eq!(find(&lib, "カラス"), [5]);
        assert_eq!(find(&lib, "ｶﾞﾗｽ"), [4], "half-width kana");
        assert_eq!(find(&lib, "ラス　事変"), [4], "ideographic space");
        assert_eq!(find(&lib, "京"), [4]);
        assert_eq!(find(&lib, "방탄 봄날"), [6]);
        assert_eq!(find(&lib, "\u{1107}\u{1169}\u{11b7}"), [6], "jamo");
        assert_eq!(find(&lib, "мой"), [7]);
        assert!(find(&lib, "мои").is_empty(), "й is not и");
        for text in [
            "ガラスの部屋",
            "パリ",
            "방탄소년단",
            "й",
            "हिन्दी",
            "ไทย",
            "עִבְרִית",
        ] {
            assert_eq!(normalize(text), fold(text), "{text:?}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn quotes_and_query_syntax_are_plain_text() {
        let (lib, dir) = library("quotes");
        for search in [
            "heroes",
            "\"heroes\"",
            "“Heroes”",
            "bowie \"heroes",
            "50%_off",
        ] {
            assert_eq!(find(&lib, search), [10], "{search:?}");
        }
        for search in ["don't", "don’t stop", "STOP DON'T"] {
            assert_eq!(find(&lib, search), [11], "{search:?}");
        }
        for search in [
            "\"",
            "heroes OR real",
            "hero*",
            "NOT",
            "' OR 1=1 --",
            "\"\"\"",
            "%",
        ] {
            let found = find(&lib, search);
            assert!(found.is_empty() || found == [10], "{search:?}: {found:?}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn name_lists_search_like_the_library() {
        let (lib, dir) = library("names");
        let names = |prefix: &str, offset| {
            let request = query::FacetRequest {
                kind: "artist".into(),
                prefix: prefix.into(),
                offset,
            };
            query::facets(&lib, request).unwrap()
        };
        assert_eq!(names("marias", 0), ["The Marías"]);
        assert_eq!(names("marias the", 0), ["The Marías"]);
        assert_eq!(names("東", 0), ["東京事変"]);
        assert!(names("nobody", 0).is_empty());
        // Names that start with the text come before the ones that only contain it.
        assert_eq!(
            names("m", 0),
            ["Mø", "Fleetwood Mac", "Someone Else", "The Marías"]
        );
        assert_eq!(names("m", 1), names("m", 0)[1..]);
        assert_eq!(names("", 0).len(), TRACKS.len());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn edits_and_moves_keep_the_text_searchable() {
        let (lib, dir) = library("writers");
        let edits = personal::Edits {
            title: Some("Corazón".into()),
            tags: vec!["Été".into()],
            ..Default::default()
        };
        personal::save(&lib, 3, edits).unwrap();
        assert_eq!(find(&lib, "ete corazon"), [3]);
        reliability::relocate_track(&lib.connect().unwrap(), 1, "Año/x.wav", "Año").unwrap();
        assert_eq!(find(&lib, "ano marias"), [1]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_older_library_is_brought_up_to_date_once() {
        let (lib, dir) = library("upgrade");
        {
            let db = lib.connect().unwrap();
            for (id, (title, artist, album)) in (1..).zip(TRACKS) {
                let text = fold(&format!("{title}\n{artist}\n{album}\nmy notes"));
                db.execute(
                    "UPDATE library_tracks SET search_text=?1 WHERE id=?2",
                    params![text, id],
                )
                .unwrap();
            }
            db.execute_batch("PRAGMA user_version=6;").unwrap();
        }
        assert!(find(&lib, "marias").is_empty());
        let revision = lib.revision().unwrap();
        drop(lib);
        let lib = Library::new(&dir).unwrap();
        assert_eq!(find(&lib, "marias real life notes"), [1]);
        assert_eq!(find(&lib, "Marías"), [1]);
        assert_eq!(find(&lib, "東京"), [4]);
        assert_eq!(lib.revision().unwrap(), revision + 1);
        // The index holds exactly the stored text.
        lib.connect()
            .unwrap()
            .execute_batch(
                "INSERT INTO track_search(track_search,rank) VALUES('integrity-check',1);",
            )
            .unwrap();
        drop(lib);
        let lib = Library::new(&dir).unwrap();
        assert_eq!(lib.revision().unwrap(), revision + 1, "only once");
        drop(lib);
        let _ = std::fs::remove_dir_all(dir);
    }
}
