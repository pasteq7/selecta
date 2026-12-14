use super::*;
use std::{
    fs as disk,
    io::Write,
    time::{Duration, Instant},
};
fn lib(label: &str) -> Arc<library::Library> {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/tests")
        .join(format!(
            "{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    library::Library::new(&base).unwrap()
}
fn wave(path: &Path) {
    let mut w = hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: 1,
            sample_rate: 8000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for n in 0..8000 {
        w.write_sample(((n as f64 * 440. * std::f64::consts::TAU / 8000.).sin() * 500.) as i16)
            .unwrap();
    }
    w.finalize().unwrap();
}
fn source(lib: &library::Library, label: &str) -> PathBuf {
    let path = lib.profile.join("generated/incoming").join(label);
    disk::create_dir_all(path.join("empty/sub")).unwrap();
    wave(&path.join("音.wav"));
    disk::write(path.join("cover.txt"), b"all sidecars stay").unwrap();
    path
}
fn options(review: &Review, root: i64, remove: bool) -> ImportOptions {
    ImportOptions {
        review_id: review.id,
        root_id: root,
        destination: "Ambient".into(),
        genre_from_destination: false,
        genre: None,
        replace_genre: false,
        clean_comments: false,
        remove_sources: remove,
    }
}
/// Hold what appeared in `folder` since `before` as a finished program run's new output, the way
/// `run_program` does, and open its import review.
fn held_since(service: &Service, id: u64, folder: &Path, before: &[fs::Entry]) -> Review {
    let folder = fs::canonical(folder).unwrap();
    let new = programs::created(
        before,
        fs::inventory(&folder, &AtomicBool::new(false)).unwrap(),
    );
    let working = Working {
        folder,
        files: new.iter().filter(|e| !e.directory).cloned().collect(),
        dirs: new
            .iter()
            .filter(|e| e.directory)
            .map(|e| e.relative.clone())
            .collect(),
    };
    let sources = programs::run_sources(id, &working).unwrap();
    // The last import's run hands its chain back just after the import is marked done.
    let until = Instant::now() + Duration::from_secs(5);
    while service.data().unwrap().chain.is_some() {
        assert!(Instant::now() < until, "previous chain never ended");
        std::thread::sleep(Duration::from_millis(20));
    }
    {
        let mut d = service.data().unwrap();
        d.outputs.insert(id, sources);
        d.working.insert(id, working);
        d.chain = Some(id);
    }
    service.handoff(id).unwrap()
}
/// Everything in `folder` is the run's new output.
fn held(service: &Service, id: u64, folder: &Path) -> Review {
    held_since(service, id, folder, &[])
}
#[test]
fn import_destination_checks_only_its_own_path() {
    let lib = lib("destination-path");
    let root = lib.profile.join("generated/Library");
    disk::create_dir_all(root.join("Ambient/Deep")).unwrap();
    let outside = lib.profile.join("generated/Outside");
    disk::create_dir_all(&outside).unwrap();
    junction::create(&outside, root.join("Linked")).unwrap();
    let root_id = lib.add_root(&root).unwrap().id;
    let service = Service::new(lib.clone()).unwrap();
    let review = service.sources(vec![source(&lib, "Album")], None).unwrap();
    for (destination, ok) in [
        ("Ambient/Deep", true),
        ("", true),
        ("Missing", false),
        ("Linked", false),
        ("Ambient/../Linked", false),
    ] {
        let mut opt = options(&review, root_id, false);
        opt.destination = destination.into();
        assert_eq!(
            imports::validate(&service, &review, None, &opt).is_ok(),
            ok,
            "{destination:?}"
        );
    }
    service.shutdown();
}
#[test]
fn contextual_run_preserves_configured_working_root() {
    let lib = lib("context-working-root");
    let destination = lib.profile.join("generated/Destination");
    let working = lib.profile.join("generated/Working");
    disk::create_dir_all(destination.join("Ambient")).unwrap();
    disk::create_dir_all(&working).unwrap();
    let destination_id = lib.add_root(&destination).unwrap().id;
    let working_id = lib.add_root(&working).unwrap().id;
    let service = Service::new(lib).unwrap();
    // Hold the worker behind a review barrier. This test inspects its queued
    // contract and never executes the test binary used as a valid .exe fixture.
    service.data().unwrap().chain = Some(1);
    let executable = service
        .choice(std::env::current_exe().unwrap(), "executable")
        .unwrap()
        .0;
    let program = service
        .save_program(ProgramDraft {
            id: None,
            label: "Working root contract".into(),
            executable_choice: Some(executable),
            arguments: vec!["{url}".into()],
            directory_choice: None,
            selected_root: true,
            root_id: Some(working_id),
            auto_open: true,
        })
        .unwrap();
    let target = service
        .validate_destination(destination_id, "Ambient")
        .unwrap();
    let origin = RunOrigin {
        record_id: "generated".into(),
        release: "Generated release".into(),
        artist: "Generated artist".into(),
        scope_label: "Ambient".into(),
        provider_label: "Confirmed fixture".into(),
        destination: target,
    };
    let run = service
        .enqueue_context_run(
            program.id,
            "https://example.invalid/album".into(),
            Some(destination_id),
            Some(origin),
        )
        .unwrap();
    {
        let data = service.data().unwrap();
        let Task::Run { cwd, .. } = data.queue.front().unwrap() else {
            panic!("Expected queued program")
        };
        assert_eq!(fs::key(cwd), fs::key(&working.canonicalize().unwrap()));
        assert_eq!(
            data.jobs
                .iter()
                .find(|j| j.id == run)
                .unwrap()
                .origin
                .as_ref()
                .unwrap()
                .destination
                .root_id,
            destination_id
        );
    }
    // The run keeps its link and Discover's names; a later album-link lookup only fills gaps.
    service.set_link_release(
        run,
        Some(12),
        Some("Looked-up artist".into()),
        Some("Looked-up album".into()),
    );
    let job = service
        .overview()
        .unwrap()
        .jobs
        .into_iter()
        .find(|j| j.id == run)
        .unwrap();
    assert_eq!(job.url.as_deref(), Some("https://example.invalid/album"));
    assert_eq!(job.artist.as_deref(), Some("Generated artist"));
    assert_eq!(job.album.as_deref(), Some("Generated release"));
    assert_eq!(job.expected_tracks, Some(12));
    service.shutdown();
}
#[test]
fn import_reliability_direct_program_output_and_recoverable_removal() {
    let lib = lib("import-reliability");
    let root = lib.profile.join("generated/Library");
    disk::create_dir_all(root.join("Ambient")).unwrap();
    let root_id = lib.add_root(&root).unwrap().id;
    let service = Service::new(lib.clone()).unwrap();
    let incoming = lib.profile.join("generated/Run 42");
    disk::create_dir_all(incoming.join("Actual album")).unwrap();
    wave(&incoming.join("Actual album/song.wav"));
    disk::write(incoming.join("sidecar.txt"), b"preserved").unwrap();
    let review = held(&service, 42, &incoming);
    let job = wait(
        &service,
        service.import(options(&review, root_id, false)).unwrap(),
    );
    assert_eq!(job.state, "complete", "{:?}", job.error);
    assert!(root.join("Ambient/Actual album/song.wav").is_file());
    assert!(root.join("Ambient/sidecar.txt").is_file());
    assert!(!root.join("Ambient/Program output 42").exists());
    assert_eq!(
        library::query::browse(&lib, Default::default())
            .unwrap()
            .matching_tracks,
        1
    );
    let second_source = lib.profile.join("generated/Run 84");
    disk::create_dir_all(second_source.join("Next album")).unwrap();
    wave(&second_source.join("Next album/next.wav"));
    let second_review = held(&service, 84, &second_source);
    let second_job = wait(
        &service,
        service
            .import(options(&second_review, root_id, false))
            .unwrap(),
    );
    assert_eq!(
        second_job.state, "complete",
        "Independent program imports must not collide on generated manifests: {:?}",
        second_job.error
    );
    let song = root.join("Ambient/Actual album/song.wav");
    let original = disk::read(&song).unwrap();
    disk::write(&song, b"changed after import").unwrap();
    assert!(service
        .remove_imported(job.id)
        .unwrap_err()
        .message()
        .contains("changed"));
    assert!(song.exists());
    disk::write(&song, &original).unwrap();
    service.remove_imported(job.id).unwrap();
    assert!(!song.exists());
    assert_eq!(
        library::query::browse(&lib, Default::default())
            .unwrap()
            .matching_tracks,
        1
    );
    let removed = service
        .overview()
        .unwrap()
        .jobs
        .into_iter()
        .find(|j| j.id == job.id)
        .unwrap();
    assert_eq!(removed.state, "removed");
    assert!(removed
        .publication_stage
        .unwrap()
        .read_dir()
        .unwrap()
        .next()
        .is_some());
    // Not asked to delete them, the run's own files stay where the program wrote them.
    assert!(incoming.join("Actual album/song.wav").is_file());
    assert!(!lib.profile.join("program-output").exists());
    service.shutdown();
}
#[test]
fn working_output_removal_deletes_only_unchanged_new_items() {
    let lib = lib("working-removal");
    let cwd = lib.profile.join("generated/Working");
    disk::create_dir_all(cwd.join("Album/Disc 1")).unwrap();
    disk::create_dir_all(cwd.join("Changed")).unwrap();
    disk::create_dir_all(cwd.join("Grown")).unwrap();
    disk::create_dir_all(cwd.join("Published")).unwrap();
    wave(&cwd.join("Album/Disc 1/one.wav"));
    disk::write(cwd.join("Album/cover.txt"), b"cover").unwrap();
    disk::write(cwd.join("Changed/two.txt"), b"before").unwrap();
    disk::write(cwd.join("Grown/three.txt"), b"three").unwrap();
    disk::write(cwd.join("Published/four.txt"), b"four").unwrap();
    let cancel = AtomicBool::new(false);
    let entries = fs::inventory(&cwd, &cancel).unwrap();
    // Predates the run: never part of the working record, so it must survive.
    disk::write(cwd.join("old.txt"), b"old").unwrap();
    let working = Working {
        folder: fs::canonical(&cwd).unwrap(),
        files: entries.iter().filter(|e| !e.directory).cloned().collect(),
        dirs: entries
            .iter()
            .filter(|e| e.directory)
            .map(|e| e.relative.clone())
            .collect(),
    };
    disk::write(cwd.join("Changed/two.txt"), b"after!").unwrap();
    disk::write(cwd.join("Grown/late.txt"), b"added later").unwrap();
    let kept = fs::remove_working(&working, &[working.folder.join("Published")], &cancel).unwrap();
    assert!(!cwd.join("Album").exists());
    assert!(!cwd.join("Grown/three.txt").exists() && cwd.join("Grown/late.txt").exists());
    assert_eq!(disk::read(cwd.join("Changed/two.txt")).unwrap(), b"after!");
    assert!(cwd.join("Published/four.txt").exists());
    assert!(cwd.join("old.txt").exists());
    // Changed file + its folder, Grown folder, Published file + folder.
    assert_eq!(kept, 5);
}
/// Copies an import no longer needs are deleted on a background thread after the job
/// completes, so wait for them to go instead of checking once.
fn gone(path: &Path) {
    let until = Instant::now() + Duration::from_secs(10);
    while path.exists() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!path.exists(), "{} should be freed", path.display());
}
fn wait(s: &Service, id: u64) -> Job {
    let until = Instant::now() + Duration::from_secs(45);
    loop {
        let job = s
            .overview()
            .unwrap()
            .jobs
            .into_iter()
            .find(|j| j.id == id)
            .unwrap();
        if !["queued", "running", "importing"].contains(&job.state.as_str()) {
            return job;
        }
        assert!(Instant::now() < until, "timed out: {}", job.phase);
        std::thread::sleep(Duration::from_millis(30));
    }
}
#[test]
fn imports_merge_into_existing_artist_folders_without_overwriting() {
    let lib = lib("artist-merge");
    let root = lib.profile.join("generated/Library");
    let old = root.join("Ambient/Artist/Old album/old.wav");
    disk::create_dir_all(old.parent().unwrap()).unwrap();
    wave(&old);
    let before = fs::hash(&old).unwrap();
    let root_id = lib.add_root(&root).unwrap().id;
    let service = Service::new(lib.clone()).unwrap();
    // Program output already shaped Artist/Album.
    let output = lib.profile.join("generated/Run 7");
    disk::create_dir_all(output.join("Artist/New album")).unwrap();
    wave(&output.join("Artist/New album/new.wav"));
    let review = held(&service, 7, &output);
    let job = wait(
        &service,
        service.import(options(&review, root_id, false)).unwrap(),
    );
    assert_eq!(job.state, "complete", "{:?}", job.error);
    assert!(root.join("Ambient/Artist/New album/new.wav").is_file());
    assert_eq!(fs::hash(&old).unwrap(), before);
    // A chosen artist folder merges the same way.
    let folder = lib.profile.join("generated/incoming/Artist");
    disk::create_dir_all(folder.join("Third album")).unwrap();
    wave(&folder.join("Third album/third.wav"));
    let review = service.sources(vec![folder.clone()], None).unwrap();
    let job = wait(
        &service,
        service.import(options(&review, root_id, false)).unwrap(),
    );
    assert_eq!(job.state, "complete", "{:?}", job.error);
    assert!(root.join("Ambient/Artist/Third album/third.wav").is_file());
    // The same album again is refused without touching anything.
    let review = service.sources(vec![folder], None).unwrap();
    assert!(service
        .import(options(&review, root_id, false))
        .unwrap_err()
        .message()
        .contains("Album already in your library: Artist/Third album"));
    assert_eq!(fs::hash(&old).unwrap(), before);
    service.shutdown();
}
#[test]
fn import_refresh_is_scoped_and_clearing_preserves_output() {
    let lib = lib("scoped-import");
    let root = lib.profile.join("generated/Library");
    disk::create_dir_all(root.join("Ambient")).unwrap();
    let existing = root.join("Existing/old.wav");
    library::fixtures::create_wav(&existing, 0.2).unwrap();
    let root_id = lib.add_root(&root).unwrap().id;
    lib.scan(None).unwrap();
    let indexed = library::query::browse(&lib, Default::default())
        .unwrap()
        .tracks[0]
        .id;
    // An unrelated new file must not be visited by the import refresh.
    let unrelated = root.join("Unrelated/new.wav");
    library::fixtures::create_wav(&unrelated, 0.2).unwrap();
    let service = Service::new(lib.clone()).unwrap();
    let source = source(&lib, "New compilation");
    let review = service.sources(vec![source.clone()], None).unwrap();
    let job = wait(
        &service,
        service.import(options(&review, root_id, false)).unwrap(),
    );
    assert_eq!(job.state, "complete", "{:?}", job.error);
    let page = library::query::browse(&lib, Default::default()).unwrap();
    assert_eq!(
        page.matching_tracks, 2,
        "Only the published import was added"
    );
    assert!(page.tracks.iter().any(|t| t.id == indexed));
    let raw: String = lib
        .connect()
        .unwrap()
        .query_row(
            "SELECT json FROM import_jobs WHERE id=?",
            [job.id as i64],
            |r| r.get(0),
        )
        .unwrap();
    let mut stale: ImportRecord = serde_json::from_str(&raw).unwrap();
    assert_eq!(service.clear_finished().unwrap(), 1);
    service.journal(&mut stale).unwrap();
    assert_eq!(
        lib.connect()
            .unwrap()
            .query_row("SELECT count(*) FROM import_jobs", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0,
        "Late checkpoints must not resurrect cleared history"
    );
    assert!(service.overview().unwrap().jobs.is_empty());
    assert!(source.join("音.wav").exists());
    assert!(root.join("Ambient/New compilation/音.wav").exists());
    // A clean, verified import frees its recovery copies.
    gone(&job.stage.unwrap());
    assert!(unrelated.exists());
    service.shutdown();
}
#[test]
fn m5_import_waits_for_active_scan_before_completing() {
    let lib = lib("m5-coordinated-import");
    let service = Service::new(lib.clone()).unwrap();
    let dest = lib.profile.join("generated/music");
    disk::create_dir_all(dest.join("Ambient")).unwrap();
    let root = lib.add_root(&dest).unwrap().id;
    let source = source(&lib, "Coordinated Album");
    let review = service.sources(vec![source], None).unwrap();
    lib.busy.store(true, Ordering::SeqCst);
    let id = service.import(options(&review, root, false)).unwrap();
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        let jobs = service.overview().unwrap().jobs;
        let job = jobs.iter().find(|j| j.id == id).unwrap();
        if job.phase.contains("waiting for the active scan") {
            assert_eq!(job.state, "running");
            assert_eq!(lib.roots().unwrap()[0].tracks, 0);
            break;
        }
        assert!(Instant::now() < until, "{} {:?}", job.phase, job.warnings);
        std::thread::sleep(Duration::from_millis(20));
    }
    lib.busy.store(false, Ordering::SeqCst);
    let completed = wait(&service, id);
    assert_eq!(completed.state, "complete", "{:?}", completed.warnings);
    assert_eq!(lib.roots().unwrap()[0].tracks, 1);
    service.shutdown();
}
#[test]
fn m3_folder_zip_no_overwrite_cleanup_fallback_and_recovery() {
    let lib = lib("m3-import");
    let service = Service::new(lib.clone()).unwrap();
    let dest = lib.profile.join("generated/music");
    disk::create_dir_all(dest.join("Ambient/nested")).unwrap();
    let root = lib.add_root(&dest).unwrap().id;
    let dirs = service.destinations(root, "".into(), 0).unwrap();
    assert!(
        dirs.iter().any(|d| d.key.is_empty()) && dirs.iter().any(|d| d.key == "Ambient/nested")
    );
    disk::create_dir(dest.join("Added")).unwrap();
    assert!(service
        .destinations(root, "Added".into(), 0)
        .unwrap()
        .iter()
        .any(|d| d.key == "Added"));
    let path = source(&lib, "Album 東京");
    let before = fs::inventory(&path, &AtomicBool::new(false)).unwrap();
    let review = service.sources(vec![path.clone()], None).unwrap();
    let id = service.import(options(&review, root, true)).unwrap();
    let job = wait(&service, id);
    assert_eq!(job.state, "complete", "{:?}", job.error);
    assert_eq!(
        job.progress, job.total,
        "completed import progress must reach its total"
    );
    assert!(!path.exists());
    assert!(dest.join("Ambient/Album 東京/empty/sub").is_dir());
    assert_eq!(
        disk::read(dest.join("Ambient/Album 東京/cover.txt")).unwrap(),
        b"all sidecars stay"
    );
    // Recovery copies are freed once publication and source removal both verified.
    gone(&job.stage.unwrap());
    assert_eq!(
        fs::hash(&dest.join("Ambient/Album 東京/音.wav")).unwrap(),
        before
            .iter()
            .find(|e| e.relative == "音.wav")
            .unwrap()
            .sha256
    );
    let path = source(&lib, "Album 東京");
    let review = service.sources(vec![path.clone()], None).unwrap();
    assert!(service.import(options(&review, root, true)).is_err());
    assert!(path.exists());
    service.dismiss(review.id).unwrap();
    let zip = lib.profile.join("generated/Archive.zip");
    let mut writer = zip::ZipWriter::new(disk::File::create(&zip).unwrap());
    writer
        .start_file("album/音.wav", zip::write::SimpleFileOptions::default())
        .unwrap();
    writer
        .write_all(&disk::read(path.join("音.wav")).unwrap())
        .unwrap();
    writer
        .start_file("album/notes.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    writer.write_all(b"zip sidecar").unwrap();
    writer
        .add_directory("empty/", zip::write::SimpleFileOptions::default())
        .unwrap();
    writer.finish().unwrap();
    let zip_hash = fs::hash(&zip).unwrap();
    let review = service.sources(vec![zip.clone()], None).unwrap();
    let job = wait(
        &service,
        service.import(options(&review, root, true)).unwrap(),
    );
    assert_eq!(job.state, "complete", "{:?}", job.error);
    assert_eq!(fs::hash(&zip).unwrap(), zip_hash);
    assert!(dest.join("Ambient/Archive/empty").is_dir());
    assert!(dest.join("Ambient/Archive/album/notes.txt").exists());
    let bad = source(&lib, "Fallback");
    disk::write(bad.join("broken.ape"), b"invalid unsupported metadata").unwrap();
    let hash = fs::hash(&bad.join("broken.ape")).unwrap();
    let review = service.sources(vec![bad.clone()], None).unwrap();
    let mut opt = options(&review, root, false);
    opt.genre = Some("Ambient".into());
    opt.replace_genre = true;
    opt.clean_comments = true;
    let job = wait(&service, service.import(opt).unwrap());
    assert_eq!(job.state, "complete", "{:?}", job.error);
    assert!(!job.warnings.is_empty());
    assert_eq!(
        fs::hash(&dest.join("Ambient/Fallback/broken.ape")).unwrap(),
        hash
    );
    assert!(bad.exists());
    let parsed = lofty::read_from_path(dest.join("Ambient/Fallback/音.wav")).unwrap();
    use lofty::{file::TaggedFileExt, tag::Accessor};
    assert!(parsed
        .tags()
        .iter()
        .any(|t| t.genre().is_some_and(|g| g == "Ambient")));
    let inside = service
        .sources(vec![dest.join("Ambient/Archive")], None)
        .unwrap();
    assert!(service.import(options(&inside, root, false)).is_err());
    service.dismiss(inside.id).unwrap();
    let staged = source(&lib, "Interrupted");
    let review = Review {
        id: 1,
        sources: vec![Source {
            path: staged,
            label: "Interrupted".into(),
            zip: false,
        }],
        from_run: None,
        working_folder: None,
    };
    let rec = ImportRecord {
        job: Job {
            id: 999,
            kind: "import".into(),
            state: "running".into(),
            stage: Some(lib.profile.join("retained-stage")),
            ..Default::default()
        },
        options: options(&review, root, false),
        working: None,
        review,
    };
    lib.connect()
        .unwrap()
        .execute(
            "INSERT INTO import_jobs VALUES(999,?)",
            [serde_json::to_string(&rec).unwrap()],
        )
        .unwrap();
    let resumed = Service::new(lib).unwrap();
    assert_eq!(
        resumed
            .overview()
            .unwrap()
            .jobs
            .iter()
            .find(|j| j.id == 999)
            .unwrap()
            .state,
        "interrupted"
    );
    resumed.shutdown();
    service.shutdown();
}
#[test]
fn m3_archive_path_junction_and_payload_boundaries() {
    for name in ["COM¹.txt", "LPT2", "trailing.", "trailing "] {
        assert!(fs::component(name).is_err());
    }
    let lib = lib("m3-unsafe");
    let service = Service::new(lib.clone()).unwrap();
    let dest = lib.profile.join("generated/music");
    disk::create_dir_all(dest.join("Ambient")).unwrap();
    let root = lib.add_root(&dest).unwrap().id;
    for (i, names) in [
        ["../escape.wav", "safe.wav"],
        ["a.wav:stream", "safe.wav"],
        ["CON.wav", "safe.wav"],
        ["a.wav", "A.wav"],
        ["a/x.wav", "A/y.wav"],
        ["bad./x.wav", "safe.wav"],
    ]
    .iter()
    .enumerate()
    {
        let p = lib.profile.join(format!("generated/bad{i}.zip"));
        let mut w = zip::ZipWriter::new(disk::File::create(&p).unwrap());
        for n in names {
            w.start_file(*n, zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(b"not music").unwrap();
        }
        w.finish().unwrap();
        let review = service.sources(vec![p.clone()], None).unwrap();
        let job = wait(
            &service,
            service.import(options(&review, root, true)).unwrap(),
        );
        assert_eq!(job.state, "failed", "unsafe ZIP accepted: {names:?}");
        assert!(p.exists());
        assert!(job.published.is_empty());
        assert!(!lib.profile.join("escape.wav").exists());
    }
    let p = lib.profile.join("generated/link.zip");
    let mut w = zip::ZipWriter::new(disk::File::create(&p).unwrap());
    w.add_symlink(
        "escape",
        "../../outside",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    w.finish().unwrap();
    let review = service.sources(vec![p], None).unwrap();
    assert_eq!(
        wait(
            &service,
            service.import(options(&review, root, false)).unwrap()
        )
        .state,
        "failed"
    );
    let p = source(&lib, "Junction");
    let outside = lib.profile.join("generated/outside");
    disk::create_dir(&outside).unwrap();
    junction::create(&outside, p.join("escape")).unwrap();
    let review = service.sources(vec![p], None).unwrap();
    assert_eq!(
        wait(
            &service,
            service.import(options(&review, root, false)).unwrap()
        )
        .state,
        "failed"
    );
    assert!(serde_json::from_value::<api::Action>(
        serde_json::json!({"kind":"import","path":"C:/arbitrary","options":{}})
    )
    .is_err());
    assert!(serde_json::from_value::<api::Action>(serde_json::json!({"kind":"run","programId":1,"url":"https://example.invalid/","rootId":null})).is_ok());
    service.shutdown();
}
#[test]
fn m3_atomic_publish_source_changes_and_staged_hardlinks() {
    let lib = lib("m3-publish");
    let base = lib.profile.join("generated");
    disk::create_dir_all(&base).unwrap();
    let stage = base.join("stage");
    let target = base.join("existing");
    disk::create_dir(&stage).unwrap();
    disk::create_dir(&target).unwrap();
    disk::write(stage.join("new.txt"), b"new").unwrap();
    disk::write(target.join("old.txt"), b"old").unwrap();
    assert!(fs::publish(&stage, &target).is_err());
    assert!(stage.join("new.txt").exists());
    assert_eq!(disk::read(target.join("old.txt")).unwrap(), b"old");
    let incoming = source(&lib, "Changed");
    let before = fs::inventory(&incoming, &AtomicBool::new(false)).unwrap();
    disk::write(incoming.join("new sidecar.txt"), b"arrived after staging").unwrap();
    assert!(fs::cleanup(&incoming, &before, &AtomicBool::new(false)).is_err());
    assert!(incoming.join("音.wav").exists());
    let outside = base.join("outside.wav");
    wave(&outside);
    disk::hard_link(&outside, stage.join("linked.wav")).unwrap();
    let entries = fs::inventory(&stage, &AtomicBool::new(false)).unwrap();
    let entry = entries.iter().find(|e| e.relative == "linked.wav").unwrap();
    let before = fs::hash(&outside).unwrap();
    assert!(fs::writable_stage(&stage.join("linked.wav"), &entry.identity).is_err());
    assert_eq!(fs::hash(&outside).unwrap(), before);
    let cancelled = AtomicBool::new(true);
    assert!(fs::inventory(&stage, &cancelled).is_err());
}
#[test]
fn m3_url_arguments_and_terminal_filter() {
    let mut filter = programs::Clean::default();
    assert_eq!(filter.text(b"a\x1b[3"), "a");
    assert_eq!(filter.text(b"2mgreen\x1b[0m\x1b]title"), "green");
    assert_eq!(filter.text(b"hidden\x07\nend"), "\nend");
    for url in [
        "file:///C:/x",
        "javascript:alert(1)",
        "https://user:pass@example.com/",
        "https://example.com/%0aarg",
        "https://example.com/\narg",
        "--help",
    ] {
        assert!(programs::url(url).is_err());
    }
    let url = "https://example.invalid/item?a=1&b=$literal";
    assert!(programs::url(url).is_ok());
    let args = programs::arguments(
        &[
            "C:\\A B\\file".into(),
            "--url={url}".into(),
            "{amazonUrl}".into(),
        ],
        url,
    );
    assert_eq!(args, vec!["C:\\A B\\file", &format!("--url={url}"), url]);
    assert_eq!(programs::arguments(&["arg".into()], url), vec![url, "arg"]);
}
#[test]
fn m3_comment_option_audio_samples_and_mixed_program_zips() {
    use lofty::{
        file::{AudioFile, TaggedFileExt},
        tag::{Accessor, ItemKey},
    };
    let lib = lib("m3-tags-output");
    let service = Service::new(lib.clone()).unwrap();
    let root = lib.profile.join("generated/music");
    disk::create_dir_all(root.join("Ambient")).unwrap();
    let root_id = lib.add_root(&root).unwrap().id;
    let original = source(&lib, "Comments");
    let audio = original.join("音.wav");
    let mut parsed = lofty::read_from_path(&audio).unwrap();
    if parsed.tags().is_empty() {
        parsed.insert_tag(lofty::tag::Tag::new(parsed.primary_tag_type()));
    }
    let tag = parsed.primary_tag_mut().unwrap();
    tag.set_genre("Original genre".into());
    tag.insert_text(ItemKey::Comment, "Generated comment".into());
    parsed
        .save_to_path(&audio, lofty::config::WriteOptions::default())
        .unwrap();
    let before = fs::hash(&audio).unwrap();
    let samples = hound::WavReader::open(&audio)
        .unwrap()
        .into_samples::<i16>()
        .map(|s| s.unwrap())
        .collect::<Vec<_>>();
    let review = service.sources(vec![original.clone()], None).unwrap();
    let mut opt = options(&review, root_id, false);
    opt.clean_comments = true;
    let job = wait(&service, service.import(opt).unwrap());
    assert_eq!(job.state, "complete", "{:?}", job.error);
    let imported = root.join("Ambient/Comments/音.wav");
    let after = lofty::read_from_path(&imported).unwrap();
    assert!(after
        .tags()
        .iter()
        .any(|t| t.genre().is_some_and(|g| g == "Original genre")));
    assert!(after
        .tags()
        .iter()
        .all(|t| t.get_string(ItemKey::Comment).is_none()));
    assert_eq!(
        hound::WavReader::open(&imported)
            .unwrap()
            .into_samples::<i16>()
            .map(|s| s.unwrap())
            .collect::<Vec<_>>(),
        samples
    );
    assert_eq!(fs::hash(&audio).unwrap(), before);
    let output = lib.profile.join("generated/Output");
    disk::create_dir_all(&output).unwrap();
    disk::copy(&audio, output.join("Loose.wav")).unwrap();
    disk::write(output.join("notes.txt"), b"new sidecar").unwrap();
    let archive = output.join("Archive.zip");
    let mut zip = zip::ZipWriter::new(disk::File::create(&archive).unwrap());
    zip.start_file("inside.wav", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(&disk::read(&audio).unwrap()).unwrap();
    zip.finish().unwrap();
    let review = held(&service, 42, &output);
    let job = wait(
        &service,
        service.import(options(&review, root_id, true)).unwrap(),
    );
    assert_eq!(job.state, "complete", "{:?}", job.error);
    assert!(root.join("Ambient/Archive/inside.wav").exists());
    assert!(root.join("Ambient/Archive.zip").exists());
    assert!(root.join("Ambient/notes.txt").exists());
    assert!(root.join("Ambient/Loose.wav").exists());
    // Asked to delete them, the run's files leave its working folder, which itself stays.
    assert!(output.is_dir() && disk::read_dir(&output).unwrap().next().is_none());
    service.shutdown();
}
#[test]
#[ignore = "Explicit Windows helper process/tree and handoff check; run scripts/setup-m3-helper.ps1 first"]
fn m3_native_program_fifo_output_stop() {
    let lib = lib("m3-process");
    let service = Service::new(lib.clone()).unwrap();
    let helper = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/selecta-m3-helper.exe");
    assert!(helper.is_file(), "Build the generated helper first");
    let cwd = lib.profile.join("generated/Working 東京");
    disk::create_dir_all(&cwd).unwrap();
    wave(&cwd.join("seed.wav"));
    wave(&cwd.join("old-move.wav"));
    disk::write(cwd.join("existing.txt"), b"original").unwrap();
    let (exe, _) = service.choice(helper.clone(), "executable").unwrap();
    let (dir, _) = service.choice(cwd.clone(), "directory").unwrap();
    let make = |mode: &str, auto| ProgramDraft {
        id: None,
        label: format!("Generated {mode}"),
        executable_choice: Some(exe),
        arguments: vec![
            mode.into(),
            "{url}".into(),
            "{amazonUrl}".into(),
            "C:\\A B\\\"literal\"".into(),
        ],
        directory_choice: Some(dir),
        selected_root: false,
        root_id: None,
        auto_open: auto,
    };
    let program = service.save_program(make("success", true)).unwrap();
    let fail = service.save_program(make("fail", false)).unwrap();
    let address = "https://example.invalid/record?a=1&literal=$value";
    let dest = lib.profile.join("generated/Music");
    disk::create_dir_all(dest.join("Ambient")).unwrap();
    let root = lib.add_root(&dest).unwrap().id;
    let first = service
        .enqueue_run(program.id, address.into(), None)
        .unwrap();
    let second = service.enqueue_run(fail.id, address.into(), None).unwrap();
    let first_job = wait(&service, first);
    assert!(service.remove(first).is_err());
    assert!(service.remove(second).is_err());
    assert_eq!(first_job.state, "awaitingReview", "{:?}", first_job.error);
    assert_eq!(
        service
            .overview()
            .unwrap()
            .jobs
            .iter()
            .find(|j| j.id == second)
            .unwrap()
            .state,
        "queued"
    );
    let until = Instant::now() + Duration::from_secs(2);
    let review = loop {
        if let Some(r) = service.overview().unwrap().review {
            break r;
        }
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(review.from_run, Some(first));
    assert_eq!(review.sources[0].path, fs::canonical(&cwd).unwrap());
    let created = service.data().unwrap().working[&first].clone();
    let has = |p: &str| {
        created.files.iter().any(|e| e.relative == p) || created.dirs.iter().any(|d| d == p)
    };
    assert!(has("New Album/track.wav") && has("New Album/empty"));
    assert!(!has("existing.txt") && !has("seed.wav") && !has("renamed-existing.wav"));
    let received = disk::read_to_string(cwd.join("received-args.txt")).unwrap();
    assert!(received.contains(address) && received.contains("C:\\A B\\\"literal\""));
    let log = service.log(first).unwrap();
    assert!(
        log.len() <= 32768
            && !log.contains('\u{1b}')
            && !log.contains("hidden-title")
            && log.contains("END")
    );
    assert!(
        !dest.join("Ambient/New Album").exists(),
        "auto-open must never auto-import"
    );
    assert_eq!(
        review.working_folder.as_deref(),
        Some(fs::canonical(&cwd).unwrap().as_path())
    );
    let imported = service.import(options(&review, root, true)).unwrap();
    assert_eq!(wait(&service, imported).state, "complete");
    // Asked to delete the source: only what the run created leaves the working folder.
    assert!(!cwd.join("New Album").exists());
    assert!(cwd.join("seed.wav").exists() && cwd.join("existing.txt").exists());
    assert!(cwd.join("renamed-existing.wav").exists());
    assert!(dest.join("Ambient/New Album/cover.txt").exists());
    assert!(!dest
        .join(format!("Ambient/Program output {first}"))
        .exists());
    let failed = wait(&service, second);
    assert_eq!(failed.state, "failed");
    assert_eq!(failed.exit_code, Some(7));
    assert!(disk::metadata(cwd.join("failed-output.txt")).is_ok());
    service.remove(second).unwrap();
    assert!(cwd.join("failed-output.txt").exists());
    assert!(service.overview().unwrap().chain.is_none());
    let slow_dir = lib.profile.join("generated/Slow");
    disk::create_dir(&slow_dir).unwrap();
    wave(&slow_dir.join("seed.wav"));
    let (slow_choice, _) = service.choice(slow_dir.clone(), "directory").unwrap();
    let mut draft = make("slow", false);
    draft.directory_choice = Some(slow_choice);
    let slow = service.save_program(draft).unwrap();
    let slow_id = service.enqueue_run(slow.id, address.into(), None).unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    while !slow_dir.join("child-pid.txt").exists() {
        assert!(Instant::now() < until, "helper child never started");
        std::thread::sleep(Duration::from_millis(30));
    }
    let child_id = disk::read_to_string(slow_dir.join("child-pid.txt"))
        .unwrap()
        .parse::<u32>()
        .unwrap();
    service.cancel(slow_id).unwrap();
    assert_eq!(wait(&service, slow_id).state, "cancelled");
    std::thread::sleep(Duration::from_millis(150));
    let stamp = disk::metadata(slow_dir.join("heartbeat.txt"))
        .ok()
        .and_then(|m| m.modified().ok());
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!(
        stamp,
        disk::metadata(slow_dir.join("heartbeat.txt"))
            .ok()
            .and_then(|m| m.modified().ok()),
        "Stop left child running"
    );
    use windows_sys::Win32::{Foundation::*, System::Threading::*};
    let child = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            child_id,
        )
    };
    if !child.is_null() {
        assert_eq!(unsafe { WaitForSingleObject(child, 1000) }, WAIT_OBJECT_0);
        unsafe {
            CloseHandle(child);
        }
    }
    let second_root = lib.profile.join("generated/Second root");
    disk::create_dir(&second_root).unwrap();
    lib.add_root(&second_root).unwrap();
    let mut root_draft = make("success", false);
    root_draft.selected_root = true;
    root_draft.root_id = None;
    let root_program = service.save_program(root_draft).unwrap();
    assert!(service
        .enqueue_run(root_program.id, address.into(), None)
        .is_err());
    service.shutdown();
    let restored = Service::new(lib.clone()).unwrap();
    assert_eq!(restored.overview().unwrap().programs.len(), 4);
    assert!(restored
        .overview()
        .unwrap()
        .jobs
        .iter()
        .any(|j| j.id == imported && j.state == "complete"));
    assert!(restored
        .overview()
        .unwrap()
        .jobs
        .iter()
        .all(|j| j.kind == "import"));
    restored.shutdown();
    let report = serde_json::json!({"milestone":"M3","passed":true,"profile":library::display_path(&lib.profile),"directArgumentRoundTrip":true,"fifoAndReviewBarrier":true,"newOutputOnlyIncludingSidecarsAndEmptyDirs":true,"modifiedAndRenamedExistingExcluded":true,"boundedSanitizedLiveOutput":true,"autoOpenDidNotImport":true,"explicitHandoffImported":true,"failedExit7RetainedOutputNoHandoff":true,"stopKilledChildTree":child_id,"rootAmbiguityRejected":true,"configAndImportJournalRestart":true,"programHistorySessionOnly":true});
    disk::write(
        lib.profile.join("m3-process-report.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    println!(
        "M3_REPORT={}",
        lib.profile.join("m3-process-report.json").display()
    );
}
#[test]
fn failed_program_run_retries_in_place_with_first_baseline() {
    let lib = lib("program-retry");
    let service = Service::new(lib.clone()).unwrap();
    let cwd = lib.profile.join("generated/Retry work");
    disk::create_dir_all(&cwd).unwrap();
    let windir = std::env::var_os("SystemRoot").unwrap();
    let exe = PathBuf::from(windir).join("System32/where.exe");
    let (exe, _) = service.choice(exe, "executable").unwrap();
    let (dir, _) = service.choice(cwd.clone(), "directory").unwrap();
    let program = service
        .save_program(ProgramDraft {
            id: None,
            label: "Generated failing".into(),
            executable_choice: Some(exe),
            arguments: vec!["{url}".into()],
            directory_choice: Some(dir),
            selected_root: false,
            root_id: None,
            auto_open: false,
        })
        .unwrap();
    let id = service
        .enqueue_run(program.id, "https://example.invalid/a".into(), None)
        .unwrap();
    let job = wait(&service, id);
    assert_eq!(job.state, "failed", "{:?}", job.error);
    assert!(job.retryable);
    let baseline = service.data().unwrap().retries[&id].baseline.clone();
    // A file left by the stopped attempt must not join the baseline on retry.
    wave(&cwd.join("partial.wav"));
    service.retry_run(id).unwrap();
    assert!(
        service.retry_run(id).is_err(),
        "queued runs cannot retry twice"
    );
    let job = wait(&service, id);
    assert_eq!(job.state, "awaitingReview", "{:?}", job.error);
    assert!(job.exit_code.is_some_and(|c| c != 0));
    // Finished with output, it can still be retried until the output is imported.
    assert!(job.retryable);
    assert!(service.data().unwrap().retries.contains_key(&id));
    assert!(baseline.is_empty());
    assert!(service.log(id).unwrap().contains("--- Retry 1 ---"));
    {
        // The review reads the run's files in place: nothing is copied anywhere.
        let d = service.data().unwrap();
        assert_eq!(d.outputs[&id][0].path, fs::canonical(&cwd).unwrap());
        assert!(d.working[&id]
            .files
            .iter()
            .any(|e| e.relative == "partial.wav"));
    }
    assert!(!lib.profile.join("program-output").exists());
    // Retrying a run held for review drops that handoff and collects every attempt's files.
    service.handoff(id).unwrap();
    wave(&cwd.join("missing.wav"));
    service.retry_run(id).unwrap();
    {
        let d = service.data().unwrap();
        assert!(d.chain.is_none() && d.review.is_none() && !d.outputs.contains_key(&id));
    }
    let job = wait(&service, id);
    assert_eq!(job.state, "awaitingReview", "{:?}", job.error);
    {
        let d = service.data().unwrap();
        let files = &d.working[&id].files;
        assert!(["partial.wav", "missing.wav"]
            .iter()
            .all(|f| files.iter().any(|e| e.relative == *f)));
    }
    assert_eq!(service.overview().unwrap().jobs.len(), 1);
    // Importing the output ends retries: a rerun would import the same tracks twice.
    let root = lib.profile.join("generated/Library");
    disk::create_dir_all(root.join("Ambient")).unwrap();
    let root_id = lib.add_root(&root).unwrap().id;
    let review = service.handoff(id).unwrap();
    let import = service.import(options(&review, root_id, false)).unwrap();
    assert!(!service.data().unwrap().retries.contains_key(&id));
    assert_eq!(wait(&service, import).state, "complete");
    assert!(
        root.join("Ambient/partial.wav").is_file() && root.join("Ambient/missing.wav").is_file()
    );
    assert!(cwd.join("partial.wav").is_file());
    let job = wait(&service, id);
    assert!(!job.retryable && job.state == "complete");
    assert!(service.retry_run(id).is_err());
    service.shutdown();
}
#[test]
fn start_fresh_clears_only_confirmed_run_output_and_uses_current_program() {
    let lib = lib("program-fresh");
    let service = Service::new(lib.clone()).unwrap();
    let cwd = lib.profile.join("generated/Fresh work");
    disk::create_dir_all(cwd.join("Existing")).unwrap();
    wave(&cwd.join("old.wav"));
    let windir = std::env::var_os("SystemRoot").unwrap();
    let exe = PathBuf::from(windir).join("System32/where.exe");
    let (exe, _) = service.choice(exe, "executable").unwrap();
    let (dir, _) = service.choice(cwd.clone(), "directory").unwrap();
    let draft = |id, arguments| ProgramDraft {
        id,
        label: "Generated failing".into(),
        executable_choice: Some(exe),
        arguments,
        directory_choice: Some(dir),
        selected_root: false,
        root_id: None,
        auto_open: false,
    };
    let program = service
        .save_program(draft(None, vec!["{url}".into()]))
        .unwrap();
    let id = service
        .enqueue_run(program.id, "https://example.invalid/a".into(), None)
        .unwrap();
    assert_eq!(wait(&service, id).state, "failed");
    // What a stopped download leaves behind, next to what was there before the run.
    disk::create_dir(cwd.join("Album")).unwrap();
    wave(&cwd.join("Album/01.wav"));
    disk::write(cwd.join("Album/02.wav.part"), b"half a track").unwrap();
    wave(&cwd.join("Existing/new.wav"));
    wave(&cwd.join("loose.wav"));
    wave(&cwd.join("changed.wav"));
    assert!(
        service.start_fresh(id).is_err(),
        "nothing is deleted before the person has seen the list"
    );
    let plan = service.fresh_plan(id).unwrap();
    assert_eq!((plan.files, plan.folders, plan.more), (5, 1, 0));
    assert_eq!(
        plan.paths,
        ["Album/", "Existing/new.wav", "changed.wav", "loose.wav"]
    );
    // Changed or added after the check: neither was confirmed, so both stay.
    disk::OpenOptions::new()
        .append(true)
        .open(cwd.join("changed.wav"))
        .unwrap()
        .write_all(b"more")
        .unwrap();
    wave(&cwd.join("late.wav"));
    // A command line fixed since the run began applies to the fresh start.
    service
        .save_program(draft(Some(program.id), vec!["/Q".into(), "{url}".into()]))
        .unwrap();
    service.start_fresh(id).unwrap();
    assert!(
        service.start_fresh(id).is_err(),
        "a queued run cannot restart"
    );
    let job = wait(&service, id);
    assert_eq!(job.state, "failed", "{:?}", job.error);
    assert!(!cwd.join("Album").exists());
    assert!(!cwd.join("loose.wav").exists());
    assert!(!cwd.join("Existing/new.wav").exists());
    assert!(cwd.join("Existing").is_dir() && cwd.join("old.wav").exists());
    assert!(cwd.join("changed.wav").exists() && cwd.join("late.wav").exists());
    assert!(job.warnings.iter().any(|w| w.contains("kept 1 item")));
    let log = service.log(id).unwrap();
    assert!(log.contains("--- Fresh start 1 ---"));
    assert!(log.contains("updated command line"));
    {
        let d = service.data().unwrap();
        let retry = &d.retries[&id];
        assert_eq!(retry.program.arguments, ["/Q", "{url}"]);
        assert!(retry.plan.is_none());
        // Kept files belong to the new baseline, so the fresh attempt does not import them.
        assert!(retry.baseline.iter().any(|e| e.relative == "late.wav"));
        assert!(retry.baseline.iter().any(|e| e.relative == "changed.wav"));
    }
    assert!(job
        .error
        .is_some_and(|e| e.contains("no new importable output")));
    // A plain retry after a fresh start still resumes in place.
    service.retry_run(id).unwrap();
    assert_eq!(wait(&service, id).state, "failed");
    assert!(service.log(id).unwrap().contains("--- Retry 2 ---"));
    service.shutdown();
}
fn tagged(path: &Path, genre: &str, artist: &str) {
    use lofty::{
        file::{AudioFile, TaggedFileExt},
        tag::Accessor,
    };
    disk::create_dir_all(path.parent().unwrap()).unwrap();
    wave(path);
    let mut parsed = lofty::read_from_path(path).unwrap();
    if parsed.tags().is_empty() {
        parsed.insert_tag(lofty::tag::Tag::new(parsed.primary_tag_type()));
    }
    let tag = parsed.primary_tag_mut().unwrap();
    if !genre.is_empty() {
        tag.set_genre(genre.into());
    }
    tag.set_artist(artist.into());
    parsed
        .save_to_path(path, lofty::config::WriteOptions::default())
        .unwrap();
}
fn genres_of(service: &Service, root: i64) -> HashMap<String, Option<String>> {
    service
        .genre_folders()
        .unwrap()
        .into_iter()
        .filter(|f| f.place.root_id == root)
        .map(|f| (f.place.destination, f.genre))
        .collect()
}
#[test]
fn genre_folders_follow_each_root_layout() {
    let lib = lib("genre-layouts");
    let by_genre = lib.profile.join("generated/ByGenre");
    tagged(
        &by_genre.join("Techno/Artist A/Album/a.wav"),
        "Techno",
        "Artist A",
    );
    tagged(
        &by_genre.join("House/Artist B/Album/b.wav"),
        "house",
        "Artist B",
    );
    disk::create_dir_all(by_genre.join("Dub")).unwrap();
    let by_artist = lib.profile.join("generated/ByArtist");
    tagged(&by_artist.join("Artist C/Album/c.wav"), "IDM", "Artist C");
    tagged(&by_artist.join("Artist D/Album/d.wav"), "", "Artist D");
    disk::create_dir_all(by_artist.join("New Artist")).unwrap();
    let genre_root = lib.add_root(&by_genre).unwrap().id;
    let artist_root = lib.add_root(&by_artist).unwrap().id;
    lib.scan(None).unwrap();
    let service = Service::new(lib.clone()).unwrap();
    let genres = genres_of(&service, genre_root);
    assert_eq!(genres["Techno"].as_deref(), Some("Techno"));
    assert_eq!(
        genres["House"].as_deref(),
        Some("house"),
        "The library's own spelling is written"
    );
    assert_eq!(
        genres["Dub"].as_deref(),
        Some("Dub"),
        "A new folder among genre folders is a genre folder"
    );
    let artists = genres_of(&service, artist_root);
    assert_eq!(artists.len(), 3);
    assert!(
        artists.values().all(Option::is_none),
        "Artist folders never become genres: {:?}",
        artists
    );
    service.shutdown();
}
#[test]
fn import_genre_fills_missing_or_replaces_on_request() {
    use lofty::{file::TaggedFileExt, tag::Accessor};
    let genre_of = |path: &Path| {
        lofty::read_from_path(path)
            .unwrap()
            .tags()
            .iter()
            .find_map(|t| t.genre().map(|g| g.into_owned()))
    };
    let lib = lib("genre-fill");
    let root = lib.profile.join("generated/music");
    disk::create_dir_all(root.join("Ambient")).unwrap();
    let root_id = lib.add_root(&root).unwrap().id;
    let service = Service::new(lib.clone()).unwrap();
    let incoming = lib.profile.join("generated/incoming/Fill");
    tagged(&incoming.join("kept.wav"), "Original genre", "Someone");
    tagged(&incoming.join("missing.wav"), "", "Someone");
    let kept_hash = fs::hash(&incoming.join("kept.wav")).unwrap();
    let review = service.sources(vec![incoming.clone()], None).unwrap();
    let mut opt = options(&review, root_id, false);
    opt.genre = Some("  Ambient ".into());
    let job = wait(&service, service.import(opt).unwrap());
    assert_eq!(job.state, "complete", "{:?}", job.error);
    let out = root.join("Ambient/Fill");
    assert_eq!(
        fs::hash(&out.join("kept.wav")).unwrap(),
        kept_hash,
        "A file that has a genre is left byte for byte"
    );
    assert_eq!(
        genre_of(&out.join("missing.wav")).as_deref(),
        Some("Ambient")
    );
    let again = lib.profile.join("generated/incoming/Replace");
    tagged(&again.join("kept.wav"), "Original genre", "Someone");
    let review = service.sources(vec![again], None).unwrap();
    let mut opt = options(&review, root_id, false);
    opt.genre = Some("Ambient".into());
    opt.replace_genre = true;
    let job = wait(&service, service.import(opt).unwrap());
    assert_eq!(job.state, "complete", "{:?}", job.error);
    assert_eq!(
        genre_of(&root.join("Ambient/Replace/kept.wav")).as_deref(),
        Some("Ambient")
    );
    let review = service
        .sources(vec![lib.profile.join("generated/incoming/Fill")], None)
        .unwrap();
    let mut opt = options(&review, root_id, false);
    opt.genre = Some("Bad\ngenre".into());
    assert!(service.import(opt).is_err());
    service.shutdown();
}
#[test]
fn journals_from_before_explicit_genres_still_load() {
    let old: ImportOptions = serde_json::from_str(r#"{"reviewId":1,"destination":"Ambient","rootId":1,"genreFromDestination":true,"cleanComments":true,"removeSources":false}"#).unwrap();
    assert!(old.genre_from_destination && old.genre.is_none() && !old.replace_genre);
}
#[test]
fn run_imports_read_only_unchanged_run_files_from_the_working_folder() {
    let lib = lib("run-in-place");
    let root = lib.profile.join("generated/Library");
    disk::create_dir_all(root.join("Ambient")).unwrap();
    let root_id = lib.add_root(&root).unwrap().id;
    let service = Service::new(lib.clone()).unwrap();
    let cwd = lib.profile.join("generated/Downloads");
    disk::create_dir_all(cwd.join("Album")).unwrap();
    wave(&cwd.join("Album/one.wav"));
    let review = held(&service, 5, &cwd);
    // Added to the working folder after the run, this is not part of its output.
    disk::write(cwd.join("Album/later.txt"), b"not the run's").unwrap();
    let song = cwd.join("Album/one.wav");
    let original = disk::read(&song).unwrap();
    disk::write(&song, b"changed after the run").unwrap();
    let job = wait(
        &service,
        service.import(options(&review, root_id, true)).unwrap(),
    );
    assert_eq!(job.state, "failed");
    assert!(job.error.unwrap().contains("Album/one.wav changed"));
    assert!(!root.join("Ambient/Album").exists());
    assert_eq!(disk::read(&song).unwrap(), b"changed after the run");
    // Put back as the run left it, the import can be retried from history.
    disk::write(&song, &original).unwrap();
    let review = service.retry(job.id).unwrap();
    assert_eq!(review.from_run, Some(5));
    let job = wait(
        &service,
        service.import(options(&review, root_id, true)).unwrap(),
    );
    assert_eq!(job.state, "complete", "{:?}", job.error);
    assert!(root.join("Ambient/Album/one.wav").is_file());
    assert!(!root.join("Ambient/Album/later.txt").exists());
    // Deleting the program's output takes only what the run created.
    assert!(!song.exists());
    assert!(cwd.join("Album/later.txt").is_file());
    assert!(!lib.profile.join("program-output").exists());
    service.shutdown();
}
#[test]
fn runs_working_in_a_music_root_import_without_touching_the_rest() {
    let lib = lib("run-in-root");
    let root = lib.profile.join("generated/Root");
    disk::create_dir_all(root.join("Ambient/Old")).unwrap();
    wave(&root.join("Ambient/Old/old.wav"));
    let root_id = lib.add_root(&root).unwrap().id;
    let service = Service::new(lib.clone()).unwrap();
    let before = fs::snapshot(&root, &AtomicBool::new(false)).unwrap();
    disk::create_dir_all(root.join("Artist/Album")).unwrap();
    wave(&root.join("Artist/Album/new.wav"));
    let review = held_since(&service, 9, &root, &before);
    let job = wait(
        &service,
        service.import(options(&review, root_id, true)).unwrap(),
    );
    assert_eq!(job.state, "complete", "{:?}", job.error);
    assert!(root.join("Ambient/Artist/Album/new.wav").is_file());
    assert!(!root.join("Artist").exists());
    assert!(root.join("Ambient/Old/old.wav").is_file());
    // Output written inside the destination itself cannot be imported into it.
    let before = fs::snapshot(&root, &AtomicBool::new(false)).unwrap();
    disk::create_dir_all(root.join("Ambient/Stray")).unwrap();
    wave(&root.join("Ambient/Stray/stray.wav"));
    let review = held_since(&service, 10, &root, &before);
    assert!(service
        .import(options(&review, root_id, false))
        .unwrap_err()
        .message()
        .contains("wrote into the import destination"));
    service.shutdown();
}
#[test]
fn old_program_output_copies_are_swept_unless_an_unfinished_import_names_them() {
    let lib = lib("sweep");
    let base = lib.profile.join("program-output");
    disk::create_dir_all(base.join("1/Program output/Album")).unwrap();
    disk::write(base.join("1/Program output/Album/a.wav"), b"x").unwrap();
    disk::create_dir_all(base.join("2-retry1/Program output")).unwrap();
    disk::write(base.join("2-retry1/Program output/b.wav"), b"x").unwrap();
    let held = base.join("2-retry1/Program output");
    let record = ImportRecord {
        job: Job {
            id: 3,
            kind: "import".into(),
            state: "failed".into(),
            ..Default::default()
        },
        review: Review {
            id: 4,
            sources: vec![Source {
                path: held.clone(),
                label: "Program output 2".into(),
                zip: false,
            }],
            from_run: Some(2),
            working_folder: None,
        },
        options: ImportOptions {
            review_id: 4,
            destination: String::new(),
            root_id: 1,
            genre_from_destination: false,
            genre: None,
            replace_genre: false,
            clean_comments: false,
            remove_sources: false,
        },
        working: None,
    };
    let db = lib.connect().unwrap();
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS import_jobs(id INTEGER PRIMARY KEY,json TEXT NOT NULL)",
    )
    .unwrap();
    db.execute(
        "INSERT INTO import_jobs VALUES(?1,?2)",
        rusqlite::params![3i64, serde_json::to_string(&record).unwrap()],
    )
    .unwrap();
    let service = Service::new(lib.clone()).unwrap();
    gone(&base.join("1"));
    assert!(held.join("b.wav").is_file());
    service.shutdown();
}
