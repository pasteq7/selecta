//! Which import destinations are genre folders. Music roots come laid out as Genre/Artist/Album,
//! Artist/Album or a mix of both, so a folder's name alone says nothing: the library's own tags
//! decide. Only a top-level folder can be a genre folder; the root and anything deeper never are.
use super::*;
use std::collections::HashSet;

/// A top-level folder of a music root, offered as a one-click import destination.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopFolder {
    #[serde(flatten)]
    pub place: RunDestination,
    /// The genre imports into this folder are tagged with, when it is a genre folder.
    pub genre: Option<String>,
}

/// The genres and artists the library's tags know, folded for comparison with folder names.
pub(super) struct Known {
    /// Folded genre → its most used spelling, so imports match what the library already shows.
    genres: HashMap<String, String>,
    artists: HashSet<String>,
}

enum Kind {
    Genre(String),
    Artist,
    Unknown,
}

impl Known {
    pub fn load(lib: &library::Library) -> Result<Self> {
        let db = lib.connect()?;
        let mut genres = HashMap::new();
        let mut stmt = db
            .prepare("SELECT genre FROM library_tracks WHERE removed=0 AND trim(genre)<>'' AND genre<>'Unknown genre' GROUP BY genre ORDER BY COUNT(*) DESC, genre")
            .map_err(err)?;
        for genre in stmt.query_map([], |r| r.get::<_, String>(0)).map_err(err)? {
            let genre = genre.map_err(err)?;
            genres
                .entry(library::fold(genre.trim()))
                .or_insert_with(|| genre.trim().to_owned());
        }
        let mut artists = HashSet::new();
        let mut stmt = db
            .prepare("SELECT artist FROM library_tracks WHERE removed=0 UNION SELECT album_artist FROM library_tracks WHERE removed=0")
            .map_err(err)?;
        for artist in stmt.query_map([], |r| r.get::<_, String>(0)).map_err(err)? {
            let artist = library::fold(artist.map_err(err)?.trim());
            if !artist.is_empty() {
                artists.insert(artist);
            }
        }
        Ok(Self { genres, artists })
    }
    /// The genre of each of one root's top-level folders. A folder named like a genre in the
    /// library is a genre folder, and one named like an artist is not. A folder that matches
    /// neither (new, empty or untagged) follows the rest of the root: a genre folder when the
    /// root's other folders are mostly genres.
    pub fn classify(&self, names: &[String]) -> Vec<Option<String>> {
        let kinds: Vec<Kind> = names
            .iter()
            .map(|name| {
                let folded = library::fold(name.trim());
                if let Some(genre) = self.genres.get(&folded) {
                    Kind::Genre(genre.clone())
                } else if self.artists.contains(&folded) {
                    Kind::Artist
                } else {
                    Kind::Unknown
                }
            })
            .collect();
        let genres = kinds.iter().filter(|k| matches!(k, Kind::Genre(_))).count();
        let artists = kinds.iter().filter(|k| matches!(k, Kind::Artist)).count();
        let genre_layout = genres > artists;
        kinds
            .into_iter()
            .zip(names)
            .map(|(kind, name)| match kind {
                Kind::Genre(genre) => Some(genre),
                Kind::Artist => None,
                Kind::Unknown => genre_layout
                    .then(|| name.trim().to_owned())
                    .filter(|n| !n.is_empty()),
            })
            .collect()
    }
}

/// A genre typed or suggested for an import, trimmed; none when blank.
pub(super) fn clean(genre: Option<String>) -> Result<Option<String>> {
    let Some(genre) = genre.map(|g| g.trim().to_owned()).filter(|g| !g.is_empty()) else {
        return Ok(None);
    };
    if genre.chars().count() > 200 || genre.chars().any(char::is_control) {
        return Err("Genre must be one line of at most 200 characters".into());
    }
    Ok(Some(genre))
}
