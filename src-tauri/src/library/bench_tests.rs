//! Library benchmark behind docs/product/PERFORMANCE.md. Ignored by default: it writes a
//! generated library of SELECTA_BENCH_TRACKS tracks (default 20,000) under .local/bench and
//! prints scan, search and database-size figures. It leaves an app profile with that library in
//! .local/profiles/bench-<tracks>, for scripts/measure-startup.mjs and measure-process.ps1.
//! With SELECTA_BENCH_ROOT set to a music folder, it scans that folder instead (read-only, as
//! any library root) into .local/profiles/bench-real, and searches for generic words.
//! `search_benchmark` times search alone on a library that is already indexed.
//! Run it in release mode:
//! `cargo test --release --locked --manifest-path src-tauri/Cargo.toml library::bench_tests -- --ignored --nocapture`
use super::*;
use std::time::{Duration, Instant};

const TRACKS_PER_ALBUM: usize = 10;
const ALBUMS_PER_ARTIST: usize = 4;
const GENRES: [&str; 8] = [
    "Ambient",
    "Electronic",
    "Jazz",
    "Rock",
    "Hip-Hop",
    "Classical",
    "Folk",
    "Soul",
];
const WORDS: [&str; 16] = [
    "Night", "River", "Glass", "Morning", "Echo", "Silver", "Distant", "Garden", "Signal", "Ember",
    "Hollow", "Velvet", "Static", "Harbor", "Lantern", "Drift",
];

const REAL_SEARCHES: [&str; 4] = ["love", "night", "the best", "zzz"];
const GENERATED_SEARCHES: [&str; 4] = ["velvet", "harbor 12", "lantern drift", "zzz"];

fn word(n: usize) -> &'static str {
    WORDS[n % WORDS.len()]
}

/// Writes the generated library once per size and reuses it on later runs.
fn generate(music: &Path, tracks: usize) {
    let marker = music.join(".complete");
    if marker.exists() {
        return;
    }
    let albums = tracks.div_ceil(TRACKS_PER_ALBUM);
    for album in 0..albums {
        let artist = album / ALBUMS_PER_ARTIST;
        let artist_name = format!("{} {} {artist}", word(artist), word(artist / 7 + 3));
        let album_name = format!("{} {} {album}", word(album * 5 + 1), word(album / 3 + 9));
        let dir = music.join(&artist_name).join(&album_name);
        for t in 0..TRACKS_PER_ALBUM.min(tracks - album * TRACKS_PER_ALBUM) {
            let title = format!("{} {} {}", word(album + t), word(t * 3 + 2), t + 1);
            let file = dir.join(format!("{:02} {title}.wav", t + 1));
            fixtures::create_wav(&file, 0.25).unwrap();
            fixtures::tag(
                &file,
                fixtures::Tags {
                    title: &title,
                    artist: &artist_name,
                    album: &album_name,
                    genre: GENRES[artist % GENRES.len()],
                    year: 1970 + (album % 55) as u32,
                    track: t as u32 + 1,
                    disc: 1,
                    edition: "",
                    picture: None,
                },
            )
            .unwrap();
        }
    }
    std::fs::write(marker, b"").unwrap();
}

fn percentile(sorted: &[Duration], p: f64) -> f64 {
    let i = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[i].as_secs_f64() * 1000.
}

/// Every prefix of each text, as someone typing it one letter at a time would ask for.
fn keystrokes(texts: &[&str]) -> Vec<String> {
    texts
        .iter()
        .flat_map(|text| {
            text.char_indices()
                .map(|(i, c)| text[..i + c.len_utf8()].to_string())
        })
        .collect()
}

/// Times a page of 50 rows for each search in the tracks and albums views, sorted. The first
/// round only warms the cache.
fn type_searches(lib: &Library, typed: &[String]) -> Vec<Duration> {
    let mut samples = Vec::new();
    for round in 0..5 {
        for view in [query::View::Tracks, query::View::Albums] {
            for search in typed {
                let mut request = query::Request {
                    view,
                    ..Default::default()
                };
                request.filter.search = search.clone();
                let started = Instant::now();
                query::browse(lib, request).unwrap();
                if round > 0 {
                    samples.push(started.elapsed());
                }
            }
        }
    }
    samples.sort();
    samples
}

fn dir_bytes(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("library.sqlite3")
        })
        .map(|e| e.metadata().unwrap().len())
        .sum()
}

#[test]
#[ignore = "Explicit benchmark: writes a generated library under .local/bench; run with --release"]
fn library_benchmark() {
    let real = std::env::var_os("SELECTA_BENCH_ROOT").map(PathBuf::from);
    let generated: usize = std::env::var("SELECTA_BENCH_TRACKS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(20_000);
    let local = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local");
    let (music, profile) = match &real {
        Some(root) => (root.clone(), local.join("profiles/bench-real")),
        None => (
            local.join(format!("bench/music-{generated}")),
            local.join(format!("profiles/bench-{generated}")),
        ),
    };
    let _ = std::fs::remove_dir_all(&profile);
    std::fs::create_dir_all(&profile).unwrap();
    std::fs::write(profile.join(".selecta-profile"), crate::profile::IDENTITY).unwrap();
    if real.is_none() {
        let generating = Instant::now();
        generate(&music, generated);
        eprintln!("generated in {:.1}s", generating.elapsed().as_secs_f64());
    }

    let lib = Library::new(&profile).unwrap();
    lib.add_root(&music).unwrap();
    let first = Instant::now();
    lib.scan(None).unwrap();
    let first = first.elapsed();
    let indexed: i64 = lib
        .connect()
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM library_tracks WHERE removed=0",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let tracks = indexed as usize;
    if real.is_none() {
        assert_eq!(tracks, generated, "every generated track indexed");
    }
    let rescan = Instant::now();
    lib.scan(None).unwrap();
    let rescan = rescan.elapsed();

    // What the Library asks for while someone types: one keystroke at a time, a page of
    // 50 rows, in the tracks and albums views.
    let typed = keystrokes(if real.is_some() {
        &REAL_SEARCHES
    } else {
        &GENERATED_SEARCHES
    });
    let samples = type_searches(&lib, &typed);
    let mut open = Vec::new();
    for round in 0..11 {
        let started = Instant::now();
        query::browse(
            &lib,
            query::Request {
                view: query::View::Albums,
                ..Default::default()
            },
        )
        .unwrap();
        if round > 0 {
            open.push(started.elapsed());
        }
    }
    open.sort();

    let _ = lib
        .connect()
        .unwrap()
        .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    let db_bytes = dir_bytes(&lib.profile);
    let (albums, with_art): (i64, i64) = lib
        .connect()
        .unwrap()
        .query_row(
            "SELECT COUNT(DISTINCT album_key),COUNT(DISTINCT CASE WHEN art_key IS NOT NULL THEN album_key END) FROM library_tracks WHERE removed=0",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    println!("SELECTA_BENCH tracks={tracks} albums={albums} albums_with_art={with_art}");
    println!(
        "SELECTA_BENCH first_scan_s={:.2} tracks_per_s={:.0}",
        first.as_secs_f64(),
        tracks as f64 / first.as_secs_f64()
    );
    println!(
        "SELECTA_BENCH unchanged_rescan_s={:.2}",
        rescan.as_secs_f64()
    );
    println!(
        "SELECTA_BENCH search_ms p50={:.1} p95={:.1} max={:.1} samples={}",
        percentile(&samples, 0.5),
        percentile(&samples, 0.95),
        percentile(&samples, 1.),
        samples.len()
    );
    println!(
        "SELECTA_BENCH album_grid_page_ms p50={:.1} p95={:.1}",
        percentile(&open, 0.5),
        percentile(&open, 0.95)
    );
    println!(
        "SELECTA_BENCH database_mb={:.1} kb_per_track={:.2}",
        db_bytes as f64 / 1_048_576.,
        db_bytes as f64 / 1024. / tracks as f64
    );

    if real.is_some() {
        return;
    }
    // A second root with one full-length CD-quality track, for measuring the app while it
    // plays (the generated tracks above last a quarter of a second). Added after the figures.
    let playback = local.join("bench/playback");
    let long = playback.join("Benchmark Playback/01 Benchmark Playback.wav");
    if !long.exists() {
        long_wav(&long, 600);
    }
    let root = lib.add_root(&playback).unwrap();
    lib.scan(Some(root.id)).unwrap();
}

/// Search figures alone, on a library that is already indexed. SELECTA_BENCH_PROFILE names an app
/// profile to search: use a copy, since opening it upgrades its database. SELECTA_BENCH_SEARCHES
/// replaces the searched texts (separated by `|`).
#[test]
#[ignore = "Explicit benchmark: needs SELECTA_BENCH_PROFILE; run with --release"]
fn search_benchmark() {
    let Some(profile) = std::env::var_os("SELECTA_BENCH_PROFILE").map(PathBuf::from) else {
        return eprintln!("SELECTA_BENCH_PROFILE is not set; nothing to search");
    };
    let opening = Instant::now();
    let lib = Library::new(&profile).unwrap();
    println!(
        "SELECTA_BENCH open_library_ms={:.0}",
        opening.elapsed().as_secs_f64() * 1000.
    );
    let chosen = std::env::var("SELECTA_BENCH_SEARCHES").unwrap_or(REAL_SEARCHES.join("|"));
    let typed = keystrokes(&chosen.split('|').collect::<Vec<_>>());
    let samples = type_searches(&lib, &typed);
    println!(
        "SELECTA_BENCH search_ms p50={:.1} p95={:.1} max={:.1} samples={}",
        percentile(&samples, 0.5),
        percentile(&samples, 0.95),
        percentile(&samples, 1.),
        samples.len()
    );
    for search in &typed {
        let one = type_searches(&lib, std::slice::from_ref(search));
        let mut request = query::Request::default();
        request.filter.search = search.clone();
        let found = query::browse(&lib, request).unwrap().total;
        println!(
            "SELECTA_BENCH   {search:?}: {found} tracks, p50={:.1} max={:.1}",
            percentile(&one, 0.5),
            percentile(&one, 1.)
        );
    }
}

/// Ten minutes of 44.1 kHz 16-bit stereo: a slowly moving chord, so the spectrum has motion.
fn long_wav(path: &Path, seconds: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 44_100,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut wav = hound::WavWriter::create(path, spec).unwrap();
    for n in 0..44_100 * seconds {
        let t = f64::from(n) / 44_100.;
        let swell = 0.5 + 0.5 * (t * 0.7).sin();
        let s = [110., 165., 220., 440. + 60. * (t * 0.2).sin(), 1760.]
            .iter()
            .enumerate()
            .map(|(i, f)| (t * f * std::f64::consts::TAU).sin() / (i + 1) as f64)
            .sum::<f64>()
            * swell
            * 3000.;
        wav.write_sample(s as i16).unwrap();
        wav.write_sample((s * 0.8) as i16).unwrap();
    }
    wav.finalize().unwrap();
}
