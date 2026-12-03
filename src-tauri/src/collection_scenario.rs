//! Explicit generated-data checks for the collection workflow milestone.
use crate::{
    library::{
        self, fixtures,
        query::{self, Filter, Request, View},
    },
    transfer,
};
use serde_json::{json, Value};
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
fn check(ok: bool, label: &str) -> library::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(format!("Collection verification: {label}").into())
    }
}
pub fn prepare(
    lib: &Arc<library::Library>,
    programs: &Arc<transfer::Service>,
) -> library::Result<Value> {
    if lib.roots()?.iter().any(|root| {
        !std::fs::canonicalize(&root.path)
            .is_ok_and(|path| path.starts_with(lib.profile.join("generated")))
    }) {
        return Err("Generated profiles only".into());
    }
    let music = lib.profile.join("generated/Collection UX");
    std::fs::create_dir_all(&music).map_err(|e| e.to_string())?;
    for album in 0..320 {
        let name = format!("Owned Horizon {album:03}");
        let folder = music.join(&name);
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        if !folder.join("cover.png").exists() {
            std::fs::write(folder.join("cover.png"), fixtures::cover(album as u8)?)
                .map_err(|e| e.to_string())?;
        }
        for track in 1..=if album == 0 { 180 } else { 1 } {
            let disc = if album == 0 { (track - 1) / 45 + 1 } else { 1 };
            let audio_folder = if album == 0 {
                folder.join(match disc {
                    1 => "Disc 1 - Opening".to_owned(),
                    2 => "Volume 2".to_owned(),
                    3 => "Vol. 3 - Score".to_owned(),
                    _ => format!("{name} - Disc {disc} (FLAC)"),
                })
            } else {
                folder.clone()
            };
            let path = audio_folder.join(format!("{track:03} Signal.wav"));
            if !path.exists() {
                fixtures::create_wav(&path, 4.)?;
                fixtures::tag(
                    &path,
                    fixtures::Tags {
                        title: if track == 1 { "First Light" } else { "Signal" },
                        artist: "Owned Ensemble",
                        album: &name,
                        genre: "Ambient",
                        year: 2024,
                        track,
                        disc: if album == 0 { 3 } else { disc },
                        edition: "",
                        picture: None,
                    },
                )?;
            }
        }
    }
    for (folder, artist, year) in [
        ("ZZ Fragments", "Guest One", 2020),
        ("ZZ Separate edition", "Guest One", 2020),
    ] {
        for track in 1..=2 {
            let path = music.join(folder).join(format!("{track}.wav"));
            if !path.exists() {
                fixtures::create_wav(&path, 0.2)?;
                fixtures::tag(
                    &path,
                    fixtures::Tags {
                        title: "Fragment",
                        artist: if track == 2 { "Guest Two" } else { artist },
                        album: "Shared name",
                        genre: "Jazz",
                        year: year + track - 1,
                        track,
                        disc: 1,
                        edition: "",
                        picture: None,
                    },
                )?;
            }
        }
    }
    if !lib
        .roots()?
        .iter()
        .any(|root| std::fs::canonicalize(&root.path).is_ok_and(|path| path == music))
    {
        lib.add_root(&music)?;
    }
    let job = lib.start("scan", None)?;
    let end = Instant::now() + Duration::from_secs(90);
    loop {
        let state = lib.status()?;
        if state.id == job && state.state == "complete" {
            break;
        }
        if state.state == "failed" || Instant::now() > end {
            return Err(format!("Fixture scan failed: {:?}", state.errors).into());
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    let report = contracts(lib)?;
    let work = lib.profile.join("generated/Program terminal");
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let helper = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("Missing repository")?
        .join(".local/selecta-m3-helper.exe");
    check(
        helper.is_file(),
        "Build the generated helper with scripts/setup-m3-helper.ps1",
    )?;
    let directory = programs.choice(work.clone(), "directory")?.0;
    for mode in ["fail", "slow"] {
        let line = format!(
            "\"{}\" {mode} {{url}} --option1 \"two words\"",
            library::display_path(&helper)
        );
        let old = programs
            .overview()?
            .programs
            .into_iter()
            .find(|program| program.label == format!("Fixture {mode}"));
        programs.save_command(transfer::CommandDraft {
            id: old.map(|p| p.id),
            label: format!("Fixture {mode}"),
            command_line: line,
            directory_choice: Some(directory),
            selected_root: false,
            root_id: None,
            auto_open: false,
        })?;
    }
    Ok(json!({"passed":true,"contracts":report,"albums":322,"tracks":503}))
}
pub fn contracts(lib: &library::Library) -> library::Result<Value> {
    use library::collection::*;
    let db = lib.connect()?;
    let source = lib
        .profile
        .join("generated/Collection UX/ZZ Fragments/1.wav");
    let before = std::fs::read(&source).map_err(|e| e.to_string())?;
    grouping(lib, false)?;
    let albums = query::browse(
        lib,
        Request {
            view: View::Albums,
            filter: Filter {
                search: "Shared name".into(),
                ..Default::default()
            },
            ..Default::default()
        },
    )?;
    check(
        albums.total == 2,
        "artist/year variants stay together; separate folders stay separate",
    )?;
    grouping(lib, true)?;
    check(
        query::browse(
            lib,
            Request {
                view: View::Albums,
                filter: Filter {
                    search: "Shared name".into(),
                    ..Default::default()
                },
                ..Default::default()
            },
        )?
        .total
            == 4,
        "strict grouping restores original distinctions",
    )?;
    grouping(lib, false)?;
    check(
        std::fs::read(&source).map_err(|e| e.to_string())? == before,
        "grouping preserves audio and tags",
    )?;
    let playlist = lib.profile.join("generated/reviewed-likes.m3u8");
    // Entry well beyond the first UI/native page, duplicate, relative, file URI and ambiguity.
    let exact = lib
        .profile
        .join("generated/Collection UX/Owned Horizon 319/001 Signal.wav");
    let uri = tauri::Url::from_file_path(&exact).map_err(|_| "File URI")?;
    std::fs::write(&playlist,format!("\u{feff}#EXTM3U\n{uri}\nCollection UX/Owned Horizon 318/001 Signal.wav\n{uri}\n001 Signal.wav\nnot-found.wav\nhttps://example.invalid/stream\n")).map_err(|e|e.to_string())?;
    let mut plans = LikePlans::default();
    let preview = plans.prepare(lib, &playlist)?;
    check(
        preview["matched"] == 2
            && preview["ambiguous"] == 1
            && preview["unmatched"] == 1
            && preview["duplicates"] == 1
            && preview["remote"] == 1,
        "full-library playlist matching and honest unresolved entries",
    )?;
    let imported = plans.apply(lib, preview["id"].as_u64().ok_or("Plan ID")?, false)?;
    check(imported["matched"] == 2, "additive import applied")?;
    let id:i64=db.query_row("SELECT id FROM library_tracks WHERE relative LIKE 'Owned Horizon 000/%' ORDER BY id LIMIT 1",[],|r|r.get(0)).map_err(|e|e.to_string())?;
    library::personal::save(
        lib,
        id,
        library::personal::Edits {
            rating: 4,
            notes: "Keep existing notes".into(),
            ..Default::default()
        },
    )?;
    like(lib, id, true)?;
    let available = genre_likes(lib, vec!["Ambient".into(), "Not a genre".into()])?;
    check(
        available["total"].as_i64().is_some_and(|total| total > 0)
            && available["genres"] == json!(["Ambient"])
            && genre_likes(lib, vec!["Ambient".into(); 51]).is_err(),
        "bounded native liked genre availability",
    )?;
    let preview = plans.prepare(lib, &playlist)?;
    plans.apply(lib, preview["id"].as_u64().unwrap(), true)?;
    check(
        !query::track(lib, id)?.favorite,
        "explicit replacement removes other likes",
    )?;
    let stale = plans.prepare(lib, &playlist)?;
    like(lib, id, true)?;
    check(
        plans
            .apply(lib, stale["id"].as_u64().unwrap(), true)
            .is_err(),
        "stale review is rejected",
    )?;
    like(lib, id, false)?;
    let metadata = library::personal::details(lib, id)?;
    check(
        !metadata.edits.favorite
            && metadata.edits.rating == 4
            && metadata.edits.notes == "Keep existing notes",
        "likes preserve typed booleans and other metadata",
    )?;
    let key: Option<String> = db
        .query_row(
            "SELECT art_key FROM library_tracks WHERE art_key IS NOT NULL LIMIT 1",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    check(
        library::artwork::palette(&lib.art_dir, key.as_deref().ok_or("Fixture art")?)?.is_some(),
        "bounded artwork palette",
    )?;
    Ok(
        json!({"albumGrouping":true,"strictGroupingReversible":true,"sourceBytesPreserved":true,"playlistBeyondVisiblePage":true,"duplicateAmbiguousMissingRemoteReported":true,"additiveAndExplicitReplace":true,"staleReviewRejected":true,"palette":true}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Needs the generated helper; run scripts/setup-m3-helper.ps1 first"]
    fn generated_collection_workflows() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".local/tests")
            .join(format!(
                "collection-{}-{}",
                std::process::id(),
                library::now()
            ));
        let lib = library::Library::new(&path).unwrap();
        let service = transfer::Service::new(lib.clone()).unwrap();
        let result = prepare(&lib, &service);
        assert!(
            prepare(&lib, &service).unwrap()["passed"]
                .as_bool()
                .unwrap(),
            "fixture setup is safely repeatable"
        );
        service.shutdown();
        assert!(result.unwrap()["passed"].as_bool().unwrap());
    }
}
