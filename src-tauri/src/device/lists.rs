//! The playlist files that go with the music: one M3U8 for each chosen playlist and for the liked
//! tracks, in a `Playlists` folder beside the artists' folders. The rest needs none,
//! since players find it in the tags.
use super::{
    compare::key,
    select::{component, stamp, Tags, Wanted},
    *,
};
use rusqlite::{Connection, OptionalExtension};
use std::{collections::HashMap, fmt::Write};

pub const FOLDER: &str = "Playlists";
pub const EXTENSION: &str = "m3u8";

/// A chosen playlist. Its file is recorded under `id`, which no track has.
pub struct List {
    id: i64,
    name: String,
    tracks: Vec<i64>,
}
/// Whether a record is a playlist file's and not a track's.
pub fn is_list(id: i64) -> bool {
    id <= 0
}

pub fn chosen(db: &Connection, settings: &Settings) -> Result<Vec<List>> {
    let mut lists: Vec<List> = Vec::new();
    for source in &settings.sources {
        let (id, name, sql) = match source {
            // In the order of an exported list of liked tracks.
            Source::Liked => (0, "Liked tracks".into(), "SELECT t.id FROM library_tracks t WHERE ?1=0 AND t.removed=0 AND t.favorite=1 ORDER BY t.artist_sort,t.album_sort,t.disc,t.track,t.id"),
            Source::Playlist { id } => {
                let name: Option<String> = db
                    .query_row("SELECT name FROM playlists WHERE id=?1", [id], |r| r.get(0))
                    .optional()
                    .map_err(err)?;
                let Some(name) = name else { continue };
                (-id, name, "SELECT t.id FROM playlist_tracks p JOIN library_tracks t ON t.id=p.track_id WHERE p.playlist_id=-?1 AND t.removed=0 ORDER BY p.position")
            }
            Source::Library
            | Source::Genre { .. }
            | Source::Artist { .. }
            | Source::Album { .. } => continue,
        };
        if lists.iter().any(|l| l.id == id) {
            continue;
        }
        let mut statement = db.prepare(sql).map_err(err)?;
        let tracks = statement
            .query_map([id], |r| r.get(0))
            .map_err(err)?
            .collect::<std::result::Result<_, _>>()
            .map_err(err)?;
        lists.push(List { id, name, tracks });
    }
    Ok(lists)
}

/// A playlist file as it should be, to compare like a track's.
pub struct File {
    pub wanted: Wanted,
    pub content: String,
}

/// The files for these playlists, with the tracks that have a path on the device. A playlist
/// without any gets no file.
pub fn files(
    lists: &[List],
    folder: &str,
    tracks: &[Wanted],
    paths: &HashMap<i64, String>,
) -> Vec<File> {
    let folder = format!("{folder}/{FOLDER}");
    let tracks: HashMap<i64, &Wanted> = tracks.iter().map(|w| (w.id, w)).collect();
    let file = |list: &List| {
        let mut content = String::from("#EXTM3U\n");
        let mut any = false;
        for id in &list.tracks {
            let (Some(w), Some(path)) = (tracks.get(id), paths.get(id)) else {
                continue;
            };
            let label = match w.tags.artist.trim() {
                "" => w.tags.title.clone(),
                artist => format!("{artist} - {}", w.tags.title),
            };
            let _ = writeln!(
                content,
                "#EXTINF:{},{}\n{}",
                w.duration.round() as i64,
                label.replace(['\r', '\n'], " "),
                relative(&folder, path)
            );
            any = true;
        }
        any.then(|| File {
            wanted: Wanted {
                id: list.id,
                online: true,
                encoding: None,
                lossless: false,
                cue: false,
                base: format!("{folder}/{}", component(&list.name, "Playlist")),
                extension: EXTENSION.into(),
                stamp: stamp(&serde_json::json!([content])),
                estimate: content.len() as u64,
                duration: 0.,
                tags: Tags {
                    title: list.name.clone(),
                    ..Tags::default()
                },
                art: None,
            },
            content,
        })
    };
    lists.iter().filter_map(file).collect()
}

/// `path` as seen from `folder`. Absolute paths would not do: the phone has its own name for each
/// storage, and an SD card's can change.
fn relative(folder: &str, path: &str) -> String {
    let (from, to): (Vec<_>, Vec<_>) = (folder.split('/').collect(), path.split('/').collect());
    let shared = from
        .iter()
        .zip(&to)
        .take_while(|(a, b)| key(a) == key(b))
        .count();
    let mut out = "../".repeat(from.len() - shared);
    out.push_str(&to[shared..].join("/"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_are_relative_to_the_playlist() {
        for (path, expected) in [
            ("Music/Selecta/A/B/1.opus", "../A/B/1.opus"),
            ("Music/Old/A/B/1.opus", "../../Old/A/B/1.opus"),
            ("Songs/A/B/1.opus", "../../../Songs/A/B/1.opus"),
        ] {
            assert_eq!(relative("Music/Selecta/Playlists", path), expected);
        }
    }
}
