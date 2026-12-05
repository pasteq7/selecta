//! Review-only duplicate candidates. Nothing here moves, deletes or rewrites music: the UI can
//! only play, reveal or open what it lists.
use super::*;
use serde::Serialize;

/// Groups returned per page.
pub const PAGE: usize = 50;
/// "Same recording" lengths may differ by this much (seconds).
const LENGTH_SLACK: f64 = 2.0;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    /// `copies` (same size, format and length: very likely the same file twice) or `recording`
    /// (same artist and title, length within two seconds: another copy, format or edition).
    pub kind: &'static str,
    pub tracks: Vec<query::Track>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub groups: Vec<Group>,
    /// Candidate groups in the whole library.
    pub total: usize,
    pub offset: usize,
}

/// (id, size, format, duration, artist_sort, title_sort) of an indexed track.
type Row = (i64, i64, String, f64, String, String);

/// Candidate groups as track IDs, copies first, each group in a stable order.
fn candidates(db: &Connection) -> Result<Vec<(&'static str, Vec<i64>)>> {
    // CUE tracks share their image's size, and fallback titles are file names, so neither
    // takes part. Only rows whose key repeats are read.
    let rows: Vec<Row> = db
        .prepare(
            "SELECT id,size,format,duration,artist_sort,title_sort FROM library_tracks
             WHERE removed=0 AND cue_index=0 AND duration>0 AND (
               (size,format) IN(SELECT size,format FROM library_tracks
                 WHERE removed=0 AND cue_index=0 AND size>0 GROUP BY size,format HAVING count(*)>1)
               OR (metadata_status<>'fallback' AND (artist_sort,title_sort) IN(SELECT artist_sort,title_sort FROM library_tracks
                 WHERE removed=0 AND cue_index=0 AND metadata_status<>'fallback' GROUP BY artist_sort,title_sort HAVING count(*)>1)))
             ORDER BY artist_sort,title_sort,duration,id",
        )
        .map_err(err)?
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
        })
        .map_err(err)?
        .collect::<std::result::Result<_, _>>()
        .map_err(err)?;

    let mut copies: std::collections::BTreeMap<(i64, String), Vec<&Row>> = Default::default();
    for row in rows.iter().filter(|r| r.1 > 0) {
        copies.entry((row.1, row.2.clone())).or_default().push(row);
    }
    let mut out: Vec<(&'static str, Vec<i64>)> = Vec::new();
    let mut in_copies = std::collections::HashSet::new();
    for group in copies.into_values() {
        // Same size and format but a different length is a coincidence, not a copy.
        let mut group = group;
        group.sort_by(|a, b| a.3.total_cmp(&b.3));
        for cluster in cluster(&group, 0.5) {
            if cluster.len() > 1 {
                in_copies.extend(cluster.iter().copied());
                out.push(("copies", cluster));
            }
        }
    }

    let mut recordings: std::collections::BTreeMap<(&str, &str), Vec<&Row>> = Default::default();
    for row in &rows {
        if !row.4.is_empty() && row.4 != fold("Unknown artist") && !row.5.is_empty() {
            recordings.entry((&row.4, &row.5)).or_default().push(row);
        }
    }
    for group in recordings.into_values() {
        for cluster in cluster(&group, LENGTH_SLACK) {
            // A cluster made only of one copies group adds nothing new.
            if cluster.len() > 1 && !cluster.iter().all(|id| in_copies.contains(id)) {
                out.push(("recording", cluster));
            }
        }
    }
    Ok(out)
}

/// Splits rows sorted by duration where neighbours are more than `slack` seconds apart.
fn cluster(rows: &[&Row], slack: f64) -> Vec<Vec<i64>> {
    let mut out: Vec<Vec<i64>> = Vec::new();
    let mut last = f64::NEG_INFINITY;
    for row in rows {
        if row.3 - last > slack || out.is_empty() {
            out.push(Vec::new());
        }
        if let Some(current) = out.last_mut() {
            current.push(row.0);
        }
        last = row.3;
    }
    out
}

pub fn find(lib: &Library, offset: usize) -> Result<Page> {
    if offset > 1_000_000 {
        return Err("Invalid duplicate page".into());
    }
    let db = lib.connect()?;
    let all = candidates(&db)?;
    let mut groups = Vec::new();
    for (kind, ids) in all.iter().skip(offset).take(PAGE) {
        let tracks = query::tracks_by_ids(&db, ids)?;
        if tracks.len() > 1 {
            groups.push(Group { kind, tracks });
        }
    }
    Ok(Page {
        groups,
        total: all.len(),
        offset,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_copies_and_recordings_but_not_distinct_tracks() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".local/tests")
            .join(format!(
                "duplicates-{}-{}",
                std::process::id(),
                crate::library::now()
            ));
        let lib = Library::new(&base).unwrap();
        let music = base.with_extension("generated-music");
        let tagged = |path: &Path, seconds: f64, title: &str, artist: &str, album: &str| {
            fixtures::create_wav(path, seconds).unwrap();
            fixtures::tag(
                path,
                fixtures::Tags {
                    title,
                    artist,
                    album,
                    genre: "Generated",
                    year: 2000,
                    track: 1,
                    disc: 1,
                    edition: "",
                    picture: None,
                },
            )
            .unwrap();
        };
        // The same file twice.
        tagged(&music.join("A/song.wav"), 3., "Song", "Band", "Album");
        std::fs::create_dir_all(music.join("A copy")).unwrap();
        std::fs::copy(music.join("A/song.wav"), music.join("A copy/song.wav")).unwrap();
        // The same recording at a slightly different length (another edition).
        tagged(&music.join("B/other.wav"), 4., "Other", "Band", "Album");
        tagged(
            &music.join("B remaster/other.wav"),
            5.,
            "Other",
            "Band",
            "Remaster",
        );
        // Same title and artist but clearly a different version.
        tagged(&music.join("C/other live.wav"), 9., "Other", "Band", "Live");
        // Distinct tracks; and untagged files with the same name are not compared by name.
        tagged(&music.join("D/solo.wav"), 2., "Solo", "Band", "Album");
        fixtures::create_wav(&music.join("E/untitled.wav"), 1.).unwrap();
        fixtures::create_wav(&music.join("F/untitled.wav"), 1.5).unwrap();
        lib.add_root(&music).unwrap();
        lib.scan(None).unwrap();

        let page = find(&lib, 0).unwrap();
        let summary: Vec<(&str, Vec<String>)> = page
            .groups
            .iter()
            .map(|g| {
                let mut paths: Vec<String> = g.tracks.iter().map(|t| t.relative.clone()).collect();
                paths.sort();
                (g.kind, paths)
            })
            .collect();
        assert_eq!(
            summary,
            [
                (
                    "copies",
                    vec!["A copy/song.wav".to_owned(), "A/song.wav".to_owned()]
                ),
                (
                    "recording",
                    vec!["B remaster/other.wav".to_owned(), "B/other.wav".to_owned()]
                ),
            ],
            "{summary:?}"
        );
        assert_eq!(page.total, 2);
        assert!(find(&lib, 2).unwrap().groups.is_empty());

        drop(lib);
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&music);
    }
}
