use crate::{
    caller,
    library::{self, playlist_files::Existing},
    library_api::Runtime,
    Fault,
};
use serde::Deserialize;
use serde_json::{json, Value};

/// One user-imported UI font, copied into the profile (`fonts/`). The UI only ever receives its
/// bytes (bounded) and loads them as a FontFace; the original file is never modified.
mod custom_font {
    use serde_json::{json, Value};
    use std::{io::Read, path::Path};
    const MAX: u64 = 12 * 1024 * 1024;
    const EXTS: [&str; 4] = ["ttf", "otf", "woff", "woff2"];
    fn valid_magic(b: &[u8]) -> bool {
        matches!(
            b.get(..4),
            Some([0, 1, 0, 0]) | Some(b"OTTO") | Some(b"true") | Some(b"wOFF") | Some(b"wOF2")
        )
    }
    fn current(profile: &Path) -> Option<std::path::PathBuf> {
        std::fs::read_dir(profile.join("fonts"))
            .ok()?
            .flatten()
            .map(|e| e.path())
            .find(|p| {
                p.extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| EXTS.contains(&x))
            })
    }
    pub fn remove(profile: &Path) -> Result<(), String> {
        if let Some(old) = current(profile) {
            std::fs::remove_file(old).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    pub fn import(profile: &Path, source: &Path) -> Result<Value, String> {
        let ext = source
            .extension()
            .and_then(|x| x.to_str())
            .map(str::to_ascii_lowercase)
            .filter(|x| EXTS.contains(&x.as_str()))
            .ok_or("Choose a .ttf, .otf, .woff or .woff2 font file")?;
        let mut bytes = Vec::new();
        std::fs::File::open(source)
            .and_then(|f| f.take(MAX + 1).read_to_end(&mut bytes))
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX {
            return Err("Font files can be up to 12 MB".into());
        }
        if !valid_magic(&bytes) {
            return Err("That file is not a valid font".into());
        }
        let stem: String = source
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Custom font")
            .chars()
            .filter(|c| c.is_alphanumeric() || " -_.()".contains(*c))
            .take(60)
            .collect();
        let dir = profile.join("fonts");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let tmp = dir.join("incoming.tmp");
        std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
        remove(profile)?;
        let dest = dir.join(format!("{}.{ext}", stem.trim()));
        std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
        load(profile)
    }
    pub fn load(profile: &Path) -> Result<Value, String> {
        use base64::Engine;
        let Some(path) = current(profile) else {
            return Ok(Value::Null);
        };
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX || !valid_magic(&bytes) {
            return Ok(Value::Null);
        }
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Custom font");
        Ok(json!({
            "name": name,
            "data": base64::engine::general_purpose::STANDARD.encode(bytes),
        }))
    }
}

#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Action {
    Like {
        id: i64,
        liked: bool,
    },
    Rate {
        id: i64,
        rating: u8,
    },
    Settings {},
    GenreLikes {
        genres: Vec<String>,
    },
    SaveArtwork {
        enabled: bool,
    },
    ReplaceArtwork {
        enabled: bool,
    },
    WriteTags {
        enabled: bool,
    },
    OnlineLyrics {
        enabled: bool,
    },
    PopularTracks {
        enabled: bool,
    },
    /// How popular an album's tracks are: the saved answer, or with `fetch` a new one from Deezer.
    Popularity {
        key: String,
        fetch: bool,
    },
    Grouping {
        strict: bool,
    },
    ChooseLikes {},
    ImportFont {},
    CustomFont {},
    RemoveFont {},
    ExportLikes {},
    ApplyLikes {
        id: u64,
        replace: bool,
    },
    Reveal {
        id: i64,
    },
    Palette {
        key: String,
    },
    Revision {},
    ArtworkSearch {
        key: String,
        query: String,
        source: library::artwork_search::Source,
    },
    ArtworkSelect {
        key: String,
        id: String,
    },
    ArtworkFile {
        key: String,
    },
    ArtworkWatch {
        key: Option<String>,
    },
    ArtworkData {
        key: String,
        data: String,
    },
    AlbumMetadata {
        key: String,
    },
    SaveAlbumMetadata {
        key: String,
        review: library::personal::AlbumReview,
        patch: library::personal::AlbumPatch,
    },
    /// Searches MusicBrainz and Deezer for releases that may match an album.
    MatchSearch {
        key: String,
        query: String,
    },
    /// Fetches one release and pairs it with the album's tracks for review.
    MatchRelease {
        key: String,
        id: String,
    },
    /// Applies the reviewed fields of a match as virtual edits (then tag write-back).
    MatchApply {
        key: String,
        review: library::personal::AlbumReview,
        track_review: String,
        patch: library::personal::AlbumPatch,
        tracks: Vec<library::metadata_match::TrackPatch>,
    },
    Playlists {},
    PlaylistCreate {
        name: String,
    },
    PlaylistRename {
        id: i64,
        name: String,
    },
    PlaylistDelete {
        id: i64,
    },
    /// Picks an image to use as a playlist cover. Returns its artwork key, null when cancelled.
    CoverImage {},
    /// The album covers of a playlist, or of the tracks in `ids`, to choose a main cover from.
    CoverChoices {
        playlist: Option<i64>,
        #[serde(default)]
        ids: Vec<i64>,
    },
    PlaylistLook {
        id: i64,
        look: library::playlists::Look,
    },
    /// Adds tracks by id and/or by a library selection. With no `playlist`, a
    /// new playlist called `name` is created first.
    PlaylistAdd {
        playlist: Option<i64>,
        name: Option<String>,
        #[serde(default)]
        ids: Vec<i64>,
        request: Option<library::query::Request>,
    },
    PlaylistRemove {
        playlist: i64,
        id: i64,
    },
    /// The ids of the playlists that already hold track `id`.
    TrackPlaylists {
        id: i64,
    },
    PlaylistMove {
        playlist: i64,
        id: i64,
        before: Option<i64>,
    },
    PlaylistExport {
        id: i64,
        name: String,
    },
    /// Picks a folder and writes one M3U8 per playlist into it.
    PlaylistsExport {
        ids: Vec<i64>,
    },
    /// Picks M3U/M3U8 files and matches them to the library, for a review.
    PlaylistsChoose {},
    /// Creates the playlists picked in review `id`.
    PlaylistsImport {
        id: u64,
        picks: Vec<library::playlist_files::Pick>,
    },
    /// Listening summary since `from` (Unix seconds, 0 = all time) in the viewer's UTC `offset` seconds.
    Stats {
        from: i64,
        to: Option<i64>,
        offset: i64,
    },
    /// A page of review-only duplicate candidates.
    Duplicates {
        offset: usize,
    },
    /// A page of folders whose tracks are indexed as more than one album.
    SplitAlbums {
        offset: usize,
    },
    /// Gives the listed tracks (one folder) the same album, album artist and/or year.
    FixSplit {
        ids: Vec<i64>,
        patch: library::personal::AlbumPatch,
    },
    /// Counted plays newest first; `before_at`/`before_id` continue after the previous page.
    RecentListens {
        before_at: Option<i64>,
        before_id: Option<i64>,
    },
    /// Liked tracks, most recently liked first; `before_at`/`before_id` continue after the previous page.
    RecentLikes {
        before_at: Option<i64>,
        before_id: Option<i64>,
    },
    /// Months and years with enough plays for a recap.
    Recaps {
        offset: i64,
    },
    /// Saves a rendered recap card (base64 PNG) where the user picks.
    RecapExport {
        name: String,
        png: String,
    },
    HistoryPaused {
        paused: bool,
    },
    ScrobbleStatus {},
    ScrobbleToken {
        token: String,
    },
    ScrobbleForget {},
    ScrobbleEnabled {
        enabled: bool,
    },
    ClearHistory {},
    /// Builds a mood mix (not saved; see `library::mixes`).
    MixBuild {
        request: library::mixes::Request,
    },
    /// Saves a living mix playlist that refreshes itself.
    MixSave {
        name: String,
        request: library::mixes::Request,
    },
    /// What a living mix is built from (for editing it).
    MixRules {
        id: i64,
    },
    /// Changes a living mix, or gives a smart playlist a mood.
    MixUpdate {
        id: i64,
        request: library::mixes::Request,
    },
    /// Rebuilds a living mix; with `max_age` only when older than that many seconds.
    MixRefresh {
        id: i64,
        max_age: Option<i64>,
    },
    /// Keeps a living mix's current tracks as a normal playlist.
    MixFreeze {
        id: i64,
    },
    /// Undoes `MixFreeze`.
    MixThaw {
        id: i64,
        request: library::mixes::Request,
    },
    /// What unsaved smart playlist rules match; `seed` shuffles a Random order.
    SmartPreview {
        rules: library::smart::Rules,
        #[serde(default)]
        seed: i64,
    },
    /// Creates a smart playlist (see `library::smart`).
    SmartSave {
        name: String,
        rules: library::smart::Rules,
    },
    SmartRules {
        id: i64,
    },
    SmartUpdate {
        id: i64,
        rules: library::smart::Rules,
    },
    /// Refills a smart playlist now; `reseed` reshuffles a Random order.
    SmartRefresh {
        id: i64,
        reseed: bool,
    },
    /// Keeps a smart playlist's current tracks as a normal playlist. Returns its seed.
    SmartFreeze {
        id: i64,
    },
    /// Undoes `SmartFreeze`.
    SmartThaw {
        id: i64,
        rules: library::smart::Rules,
        seed: i64,
    },
    /// Progress of the background mood analysis.
    Analysis {},
    AnalysisPaused {
        paused: bool,
    },
    LoudnessPaused {
        paused: bool,
    },
    /// The background pass that scores every album (only while popular tracks are on).
    PopularityPaused {
        paused: bool,
    },
}
#[tauri::command]
pub async fn collection_action(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Runtime>,
    action: Action,
) -> Result<Value, Fault> {
    caller(&window)?;
    let lib = state.lib.clone();
    let session = state.session.clone();
    let plans = state.like_plans.clone();
    let reviews = state.playlist_reviews.clone();
    let target = state.artwork_target.clone();
    let dropped = state.artwork_drop.clone();
    // Actions that wait on the network are awaited here, not from a blocking thread.
    let action = match action {
        Action::MatchSearch { key, query } => {
            return Ok(library::metadata_match::search(&lib, &key, &query).await?);
        }
        Action::MatchRelease { key, id } => {
            return Ok(library::metadata_match::release(&lib, &key, &id).await?);
        }
        Action::Popularity { key, fetch: true } => {
            let found = library::popularity::fetch(lib, &key).await?;
            return Ok(serde_json::to_value(found).map_err(library::err)?);
        }
        Action::ArtworkSearch { key, query, source } => {
            let found = library::artwork_search::search(&lib, &key, &query, source).await?;
            return Ok(json!(found));
        }
        Action::ArtworkSelect { key, id } => {
            let bytes = library::artwork_search::download(&lib, &key, &id).await?;
            return Ok(library::blocking(move || apply_image(&lib, &session, &key, &bytes)).await?);
        }
        Action::ScrobbleToken { token } => {
            return Ok(library::scrobble::set_token(lib, &token).await?);
        }
        action => action,
    };
    tauri::async_runtime::spawn_blocking(move || -> library::Result<Value> {
        match action {
            Action::AlbumMetadata { key } => library::personal::album_details(&lib, &key),
            Action::SaveAlbumMetadata { key, review, patch } => {
                let mut result = crate::sqlite::retry_busy(|| {
                    library::personal::save_album(&lib, &key, review.clone(), patch.clone())
                })?;
                let ids: Vec<i64> =
                    serde_json::from_value(result["ids"].take()).unwrap_or_default();
                result["files"] = json!(library::tagwrite::write_back(&lib, &ids)?);
                session
                    .lock()
                    .map_err(|_| "Player unavailable")?
                    .refresh_current_metadata(&lib);
                Ok(result)
            }
            Action::MatchApply {
                key,
                review,
                track_review,
                patch,
                tracks,
            } => {
                let mut result = crate::sqlite::retry_busy(|| {
                    library::metadata_match::apply(
                        &lib,
                        &key,
                        review.clone(),
                        track_review.clone(),
                        patch.clone(),
                        tracks.clone(),
                    )
                })?;
                let ids: Vec<i64> =
                    serde_json::from_value(result["ids"].take()).unwrap_or_default();
                result["files"] = json!(library::tagwrite::write_back(&lib, &ids)?);
                session
                    .lock()
                    .map_err(|_| "Player unavailable")?
                    .refresh_current_metadata(&lib);
                Ok(result)
            }
            Action::SplitAlbums { offset } => library::split::find(&lib, offset)
                .and_then(|p| serde_json::to_value(p).map_err(library::err)),
            Action::FixSplit { ids, patch } => {
                let mut result = crate::sqlite::retry_busy(|| {
                    library::split::fix(&lib, ids.clone(), patch.clone())
                })?;
                let ids: Vec<i64> =
                    serde_json::from_value(result["ids"].take()).unwrap_or_default();
                result["files"] = json!(library::tagwrite::write_back(&lib, &ids)?);
                session
                    .lock()
                    .map_err(|_| "Player unavailable")?
                    .refresh_current_metadata(&lib);
                Ok(result)
            }
            Action::Revision {} => Ok(json!(lib.revision()?)),
            Action::PlaylistMove {
                playlist,
                id,
                before,
            } => crate::sqlite::retry_busy(|| {
                library::playlists::move_track(&lib, playlist, id, before)?;
                Ok(Value::Null)
            }),
            Action::PlaylistExport { id, name } => {
                let file = rfd::FileDialog::new()
                    .set_parent(&window)
                    .set_title("Export playlist as an M3U8 file")
                    .set_file_name(format!("{name}.m3u8"))
                    .add_filter("Playlists", &["m3u8", "m3u"])
                    .save_file();
                match file {
                    Some(path) => library::playlists::export(&lib, id, &path),
                    None => Ok(Value::Null),
                }
            }
            Action::PlaylistsExport { ids } => {
                let Some(folder) = rfd::FileDialog::new()
                    .set_parent(&window)
                    .set_title("Choose a folder for the playlists")
                    .pick_folder()
                else {
                    return Ok(Value::Null);
                };
                let there = library::playlist_files::existing(&lib, &ids, &folder)?;
                let existing = if there == 0 {
                    Existing::KeepBoth
                } else {
                    match rfd::MessageDialog::new()
                        .set_parent(&window)
                        .set_title("Export playlists")
                        .set_description(format!(
                            "This folder already has {there} of these playlists. Replace {}?\n\nNo keeps the old files and adds numbered ones.",
                            if there == 1 { "it" } else { "them" }
                        ))
                        .set_buttons(rfd::MessageButtons::YesNoCancel)
                        .show()
                    {
                        rfd::MessageDialogResult::Yes => Existing::Replace,
                        rfd::MessageDialogResult::No => Existing::KeepBoth,
                        _ => return Ok(Value::Null),
                    }
                };
                library::playlist_files::export(&lib, &ids, &folder, existing)
            }
            Action::PlaylistsChoose {} => {
                let files = rfd::FileDialog::new()
                    .set_parent(&window)
                    .set_title("Import playlists from M3U or M3U8 files")
                    .add_filter("Playlists", &["m3u8", "m3u"])
                    .pick_files();
                match files {
                    Some(paths) => reviews
                        .lock()
                        .map_err(|_| "Playlist review unavailable")?
                        .prepare(&lib, &paths),
                    None => Ok(Value::Null),
                }
            }
            Action::PlaylistsImport { id, picks } => {
                let mut reviews = reviews.lock().map_err(|_| "Playlist review unavailable")?;
                crate::sqlite::retry_busy(|| reviews.apply(&lib, id, &picks))
            }
            Action::Playlists {} => library::playlists::list(&lib),
            Action::TrackPlaylists { id } => library::playlists::holding(&lib, id),
            Action::Stats { from, to, offset } => library::listens::stats(&lib, from, to, offset),
            Action::RecentListens {
                before_at,
                before_id,
            } => library::listens::recent(&lib, before_at.zip(before_id), 100),
            Action::RecentLikes {
                before_at,
                before_id,
            } => library::collection::recent_likes(&lib, before_at.zip(before_id), 100),
            Action::Recaps { offset } => library::listens::recaps(&lib, offset, 20),
            Action::Duplicates { offset } => library::duplicates::find(&lib, offset)
                .and_then(|p| serde_json::to_value(p).map_err(library::err)),
            Action::RecapExport { name, png } => {
                let file = rfd::FileDialog::new()
                    .set_parent(&window)
                    .set_title("Save recap image")
                    .set_file_name(format!("{name}.png"))
                    .add_filter("PNG image", &["png"])
                    .save_file();
                match file {
                    Some(path) => {
                        library::listens::write_png(&path, &png)?;
                        Ok(json!(path.display().to_string()))
                    }
                    None => Ok(Value::Null),
                }
            }
            Action::HistoryPaused { paused } => crate::sqlite::retry_busy(|| {
                library::listens::set_paused(&lib, paused)?;
                Ok(Value::Null)
            }),
            Action::ScrobbleStatus {} => library::scrobble::status(&lib),
            Action::ScrobbleForget {} => {
                crate::sqlite::retry_busy(|| library::scrobble::remove_token(&lib))
            }
            Action::ScrobbleEnabled { enabled } => {
                crate::sqlite::retry_busy(|| library::scrobble::set_enabled(&lib, enabled))
            }
            Action::MixBuild { request } => library::mixes::build(&lib, &request),
            Action::MixSave { name, request } => library::mixes::save(&lib, &name, &request),
            Action::MixRules { id } => library::mixes::request(&lib, id),
            Action::MixUpdate { id, request } => {
                library::mixes::update(&lib, id, &request)?;
                Ok(Value::Null)
            }
            Action::MixRefresh { id, max_age } => library::mixes::refresh(&lib, id, max_age),
            Action::MixFreeze { id } => crate::sqlite::retry_busy(|| {
                library::mixes::freeze(&lib, id)?;
                Ok(Value::Null)
            }),
            Action::SmartPreview { rules, seed } => library::smart::preview(&lib, &rules, seed),
            Action::SmartSave { name, rules } => library::smart::save(&lib, &name, &rules),
            Action::SmartRules { id } => library::smart::rules(&lib, id),
            Action::SmartUpdate { id, rules } => crate::sqlite::retry_busy(|| {
                library::smart::update(&lib, id, &rules)?;
                Ok(Value::Null)
            }),
            Action::SmartRefresh { id, reseed } => {
                crate::sqlite::retry_busy(|| library::smart::refresh(&lib, id, reseed))
            }
            Action::MixThaw { id, request } => crate::sqlite::retry_busy(|| {
                library::mixes::thaw(&lib, id, &request)?;
                Ok(Value::Null)
            }),
            Action::SmartFreeze { id } => {
                crate::sqlite::retry_busy(|| Ok(json!(library::smart::freeze(&lib, id)?)))
            }
            Action::SmartThaw { id, rules, seed } => crate::sqlite::retry_busy(|| {
                library::smart::thaw(&lib, id, &rules, seed)?;
                Ok(Value::Null)
            }),
            Action::Analysis {} => library::features::status(&lib),
            Action::AnalysisPaused { paused } => crate::sqlite::retry_busy(|| {
                library::features::set_paused(&lib, paused)?;
                library::features::status(&lib)
            }),
            Action::LoudnessPaused { paused } => crate::sqlite::retry_busy(|| {
                library::loudness::set_paused(&lib, paused)?;
                library::features::status(&lib)
            }),
            Action::PopularityPaused { paused } => crate::sqlite::retry_busy(|| {
                library::popularity::set_library_wide(&lib, !paused)?;
                library::features::status(&lib)
            }),
            Action::ClearHistory {} => crate::sqlite::retry_busy(|| {
                library::listens::clear(&lib)?;
                Ok(Value::Null)
            }),
            Action::PlaylistCreate { name } => {
                crate::sqlite::retry_busy(|| Ok(json!(library::playlists::create(&lib, &name)?)))
            }
            Action::PlaylistRename { id, name } => crate::sqlite::retry_busy(|| {
                library::playlists::rename(&lib, id, &name)?;
                Ok(Value::Null)
            }),
            Action::PlaylistDelete { id } => crate::sqlite::retry_busy(|| {
                library::playlists::delete(&lib, id)?;
                Ok(Value::Null)
            }),
            Action::CoverImage {} => match pick_image(&window, "Choose a playlist cover")? {
                Some(bytes) => Ok(json!(library::playlists::cover_image(&lib, &bytes)?)),
                None => Ok(Value::Null),
            },
            Action::CoverChoices { playlist, ids } => {
                library::playlists::cover_choices(&lib, playlist, &ids)
            }
            Action::PlaylistLook { id, look } => crate::sqlite::retry_busy(|| {
                library::playlists::set_look(&lib, id, &look).map(|_| Value::Null)
            }),
            Action::PlaylistRemove { playlist, id } => crate::sqlite::retry_busy(|| {
                library::playlists::remove(&lib, playlist, id)?;
                Ok(Value::Null)
            }),
            Action::PlaylistAdd {
                playlist,
                name,
                mut ids,
                request,
            } => {
                if let Some(mut request) = request {
                    request.view = library::query::View::Tracks;
                    request.revision = None;
                    ids.extend(library::query::resolve(&lib, &request)?);
                }
                let (target, created) = match playlist {
                    Some(id) => (id, false),
                    None => {
                        let name = name.ok_or("Name the new playlist")?;
                        (
                            crate::sqlite::retry_busy(|| library::playlists::create(&lib, &name))?,
                            true,
                        )
                    }
                };
                let (added, present) =
                    crate::sqlite::retry_busy(|| library::playlists::add(&lib, target, &ids))?;
                Ok(json!({"playlist":target,"created":created,"added":added,"present":present}))
            }
            Action::ArtworkFile { key } => {
                let Some(bytes) = pick_image(&window, "Choose cover artwork")? else {
                    return Ok(Value::Null);
                };
                apply_image(&lib, &session, &key, &bytes).map(|note| json!({ "note": note }))
            }
            Action::ArtworkWatch { key } => {
                *target.lock().map_err(|_| "Artwork unavailable")? = key;
                let result = dropped.lock().map_err(|_| "Artwork unavailable")?.take();
                Ok(result.unwrap_or(Value::Null))
            }
            Action::ArtworkData { key, data } => {
                use base64::Engine;
                if data.len() > 14 * 1024 * 1024 {
                    return Err("Image is larger than 10 MB".into());
                }
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(data)
                    .map_err(|_| "Image data is invalid")?;
                apply_image(&lib, &session, &key, &bytes)
            }
            Action::Settings {} => library::collection::info(&lib),
            Action::GenreLikes { genres } => {
                crate::sqlite::retry_busy(|| library::collection::genre_likes(&lib, genres.clone()))
            }
            Action::SaveArtwork { enabled } => {
                crate::sqlite::retry_busy(|| library::collection::save_artwork(&lib, enabled))
            }
            Action::ReplaceArtwork { enabled } => {
                crate::sqlite::retry_busy(|| library::collection::replace_artwork(&lib, enabled))
            }
            Action::WriteTags { enabled } => {
                crate::sqlite::retry_busy(|| library::collection::write_tags(&lib, enabled))
            }
            Action::OnlineLyrics { enabled } => {
                crate::sqlite::retry_busy(|| library::collection::online_lyrics(&lib, enabled))
            }
            Action::PopularTracks { enabled } => {
                crate::sqlite::retry_busy(|| library::collection::popular_tracks(&lib, enabled))
            }
            Action::Popularity { key, .. } => library::popularity::saved(&lib, &key)
                .and_then(|p| serde_json::to_value(p).map_err(library::err)),
            Action::Grouping { strict } => {
                crate::sqlite::retry_busy(|| library::collection::grouping(&lib, strict))
            }
            Action::Like { id, liked } => {
                let value =
                    crate::sqlite::retry_busy(|| library::collection::like(&lib, id, liked))?;
                session
                    .lock()
                    .map_err(|_| "Player unavailable")?
                    .refresh_metadata(&lib, id);
                Ok(value)
            }
            Action::Rate { id, rating } => {
                let value =
                    crate::sqlite::retry_busy(|| library::collection::rate(&lib, id, rating))?;
                session
                    .lock()
                    .map_err(|_| "Player unavailable")?
                    .refresh_metadata(&lib, id);
                Ok(value)
            }
            Action::ChooseLikes {} => {
                let file = rfd::FileDialog::new()
                    .set_parent(&window)
                    .set_title("Import liked tracks from an M3U playlist")
                    .add_filter("Playlists", &["m3u", "m3u8"])
                    .pick_file();
                match file {
                    Some(path) => plans
                        .lock()
                        .map_err(|_| "Playlist review unavailable")?
                        .prepare(&lib, &path),
                    None => Ok(Value::Null),
                }
            }
            Action::ImportFont {} => {
                let Some(path) = rfd::FileDialog::new()
                    .set_parent(&window)
                    .set_title("Choose a font")
                    .add_filter("Fonts", &["ttf", "otf", "woff", "woff2"])
                    .pick_file()
                else {
                    return Ok(Value::Null);
                };
                crate::profile::reject_reparse(&path)?;
                Ok(custom_font::import(&lib.profile, &path)?)
            }
            Action::CustomFont {} => Ok(custom_font::load(&lib.profile)?),
            Action::RemoveFont {} => {
                custom_font::remove(&lib.profile)?;
                Ok(Value::Null)
            }
            Action::ExportLikes {} => {
                let file = rfd::FileDialog::new()
                    .set_parent(&window)
                    .set_title("Export liked tracks as an M3U8 playlist")
                    .set_file_name("Selecta liked tracks.m3u8")
                    .add_filter("Playlists", &["m3u8", "m3u"])
                    .save_file();
                match file {
                    Some(path) => library::collection::export_likes(&lib, &path),
                    None => Ok(Value::Null),
                }
            }
            Action::ApplyLikes { id, replace } => {
                let value = plans
                    .lock()
                    .map_err(|_| "Playlist review unavailable")?
                    .apply(&lib, id, replace)?;
                let mut player = session.lock().map_err(|_| "Player unavailable")?;
                player.refresh_current_metadata(&lib);
                Ok(value)
            }
            Action::Palette { key } => Ok(json!(library::artwork::palette(&lib.art_dir, &key)?)),
            Action::Reveal { id } => {
                reveal(&lib, id)?;
                Ok(Value::Null)
            }
            Action::MatchSearch { .. }
            | Action::MatchRelease { .. }
            | Action::ArtworkSearch { .. }
            | Action::ArtworkSelect { .. }
            | Action::ScrobbleToken { .. } => unreachable!("awaited before the blocking pool"),
        }
    })
    .await
    .map_err(|e| Fault::from(e.to_string()))?
    .map_err(Into::into)
}
/// Playlist files dropped on the main window are read for a review, which the page then shows
/// (`push::PLAYLISTS_DROPPED`). False when anything else was dropped with them.
pub fn playlists_drop(runtime: &Runtime, paths: &[std::path::PathBuf]) -> bool {
    if !playlist_paths(paths) {
        return false;
    }
    let (lib, reviews, push) = (
        runtime.lib.clone(),
        runtime.playlist_reviews.clone(),
        runtime.push.clone(),
    );
    let paths = paths.to_vec();
    std::thread::spawn(move || {
        let review = match reviews.lock() {
            Ok(mut reviews) => reviews.prepare(&lib, &paths),
            Err(_) => Err("Playlist review unavailable".into()),
        };
        push.emit(
            crate::push::PLAYLISTS_DROPPED,
            review.unwrap_or_else(|e| json!({"error":e.to_string()})),
        );
    });
    true
}
pub fn playlist_paths(paths: &[std::path::PathBuf]) -> bool {
    !paths.is_empty()
        && paths
            .iter()
            .all(|path| library::playlist_files::is_playlist(path))
}
/// Handles a native file drop while the artwork picker is open. Returns false
/// when no picker wants it, so the drop continues to music import.
pub fn artwork_drop(runtime: &Runtime, paths: &[std::path::PathBuf]) -> bool {
    let Some(key) = runtime.artwork_target.lock().ok().and_then(|t| t.clone()) else {
        return false;
    };
    let result = (|| -> library::Result<Value> {
        let [path] = paths else {
            return Err("Drop one image file".into());
        };
        let image = path.extension().is_some_and(|e| {
            ["jpg", "jpeg", "png", "webp", "gif", "bmp"]
                .iter()
                .any(|x| e.eq_ignore_ascii_case(x))
        });
        if !image {
            return Err("Drop a JPEG, PNG, WebP, GIF or BMP image".into());
        }
        crate::profile::reject_reparse(path)?;
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(
            &mut std::io::Read::take(file, 10 * 1024 * 1024 + 1),
            &mut bytes,
        )
        .map_err(|e| e.to_string())?;
        apply_image(&runtime.lib, &runtime.session, &key, &bytes)
    })();
    let value = match result {
        Ok(note) => json!({"ok":true,"note":note}),
        Err(e) => json!({"ok":false,"error":e.to_string()}),
    };
    if let Ok(mut slot) = runtime.artwork_drop.lock() {
        *slot = Some(value);
    }
    true
}
/// Asks for an image file and reads it; None when cancelled. Reads one byte past the 10 MB
/// limit, so the artwork cache refuses a larger file.
fn pick_image(window: &tauri::WebviewWindow, title: &str) -> library::Result<Option<Vec<u8>>> {
    let Some(path) = rfd::FileDialog::new()
        .set_parent(window)
        .set_title(title)
        .add_filter("Images", &["jpg", "jpeg", "png", "webp", "gif", "bmp"])
        .pick_file()
    else {
        return Ok(None);
    };
    crate::profile::reject_reparse(&path)?;
    let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(
        &mut std::io::Read::take(file, 10 * 1024 * 1024 + 1),
        &mut bytes,
    )
    .map_err(|e| e.to_string())?;
    Ok(Some(bytes))
}
fn apply_image(
    lib: &library::Library,
    session: &std::sync::Arc<std::sync::Mutex<crate::session::Session>>,
    key: &str,
    bytes: &[u8],
) -> library::Result<Value> {
    let note = library::artwork_search::use_image(lib, key, bytes)?;
    session
        .lock()
        .map_err(|_| "Player unavailable")?
        .refresh_current_metadata(lib);
    Ok(json!(note))
}
pub fn reveal(lib: &library::Library, id: i64) -> library::Result<()> {
    use windows_sys::Win32::{System::Com::*, UI::Shell::*};
    let file = library::query::playback_file(lib, id)?;
    let path: Vec<u16> = library::display_path(&file.path)
        .encode_utf16()
        .chain(Some(0))
        .collect();
    // Shell APIs receive only a Rust-validated indexed file, never a renderer path.
    unsafe {
        let initialized = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        if initialized < 0 {
            return Err(format!("Explorer could not initialize ({initialized:#x})").into());
        }
        let mut pidl = std::ptr::null_mut();
        let parsed = SHParseDisplayName(
            path.as_ptr(),
            std::ptr::null_mut(),
            &mut pidl,
            0,
            std::ptr::null_mut(),
        );
        let result = if parsed >= 0 {
            SHOpenFolderAndSelectItems(pidl, 0, std::ptr::null(), 0)
        } else {
            parsed
        };
        if !pidl.is_null() {
            CoTaskMemFree(pidl.cast());
        }
        CoUninitialize();
        if result < 0 {
            return Err(format!("Explorer could not reveal this file ({result:#x})").into());
        }
    }
    Ok(())
}
