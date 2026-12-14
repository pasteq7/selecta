use super::*;
use lofty::{
    config::WriteOptions,
    file::{AudioFile, TaggedFileExt},
    tag::{Accessor, ItemKey},
};
use sha2::{Digest, Sha256};
use std::{
    fs as disk,
    io::{Read, Seek, SeekFrom, Write},
};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
pub fn directories(root: &Path) -> Result<Vec<String>> {
    let mut out = vec![String::new()];
    let mut stack = vec![(root.to_owned(), 0)];
    let _root = fs::pin_dirs(root)?;
    while let Some((dir, depth)) = stack.pop() {
        if depth > 64 {
            return Err("Destination depth exceeds 64".into());
        }
        let _pin = fs::pin_dirs(&dir)?;
        for item in disk::read_dir(&dir).map_err(err)? {
            let item = item.map_err(err)?;
            let m = disk::symlink_metadata(item.path()).map_err(err)?;
            use std::os::windows::fs::MetadataExt;
            if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                continue;
            }
            if m.is_dir() {
                let p = item.path();
                out.push(
                    p.strip_prefix(root)
                        .map_err(err)?
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
                stack.push((p, depth + 1));
                if out.len() > fs::MAX_FILES {
                    return Err(
                        "Destination tree exceeds 10,000 directories; choose a smaller root".into(),
                    );
                }
            }
        }
    }
    out.sort();
    Ok(out)
}
/// The program run whose working folder holds this source: the import reads only the files the
/// run recorded there, in place, each checked against the hash taken when the run finished.
fn own_run<'a>(
    review: &Review,
    working: Option<&'a Working>,
    source: &Source,
) -> Option<&'a Working> {
    review.from_run?;
    working.filter(|w| fs::within(&source.path, &w.folder))
}
pub fn validate(
    service: &Service,
    review: &Review,
    working: Option<&Working>,
    options: &ImportOptions,
) -> Result<PathBuf> {
    let root = service.root(options.root_id)?;
    let dest = if options.destination.is_empty() {
        root.clone()
    } else {
        root.join(fs::relative(&options.destination)?)
    };
    let dest = fs::canonical(&dest)?;
    if !dest.is_dir() || !fs::within(&dest, &root) {
        return Err("Destination escaped the chosen music root".into());
    }
    // `relative` vetted each component and `canonical` refused any junction or symlink on the way
    // down, so the folder is a real one inside the root: no need to walk the whole tree for it.
    if dest.strip_prefix(&root).map_err(err)?.components().count() > 64 {
        return Err("Destination depth exceeds 64".into());
    }
    let roots = service.lib.roots()?;
    for source in &review.sources {
        let p = fs::canonical(&source.path)?;
        if let Some(run) = own_run(review, working, source) {
            // A program may work inside a music root, so its folder is not held to the rules for
            // chosen folders; only the files it created are read, and none may be in the destination.
            if fs::within(&p, &service.lib.profile)
                && !fs::within(&p, &service.lib.profile.join("generated"))
            {
                return Err("Application data is not importable".into());
            }
            for file in &run.files {
                if fs::within(&run.folder.join(fs::relative(&file.relative)?), &dest) {
                    return Err("The program wrote into the import destination; choose another destination folder".into());
                }
            }
            continue;
        }
        if fs::within(&p, &dest) || fs::within(&dest, &p) {
            return Err("Import sources and destination must not overlap".into());
        }
        if roots
            .iter()
            .any(|r| fs::within(&p, Path::new(&r.path)) || fs::within(Path::new(&r.path), &p))
        {
            return Err("Import sources cannot overlap watched music roots".into());
        }
        if fs::within(&p, &service.lib.profile)
            && !fs::within(&p, &service.lib.profile.join("generated"))
        {
            return Err("Application data is not importable".into());
        }
        // Early dry run for folders: existing artist folders merge, existing albums/files refuse.
        if !source.zip
            && !(review.from_run.is_some() && source.label.starts_with("Program output "))
        {
            plan_merge(&p, &dest.join(&source.label), &dest, &mut vec![])?;
        }
    }
    Ok(dest)
}
/// Open a run's ZIP and check it is still the file the run recorded. The handle admits no writer,
/// so keeping it open keeps the ZIP as checked while it is extracted.
fn unchanged_zip(run: &Working, path: &Path, cancel: &AtomicBool) -> Result<disk::File> {
    let relative = path
        .strip_prefix(&run.folder)
        .map_err(err)?
        .to_string_lossy()
        .replace('\\', "/");
    let expected = run
        .files
        .iter()
        .find(|e| e.relative == relative)
        .ok_or("This ZIP is not part of the run's output")?;
    let mut file = fs::read(path)?;
    if fs::digest_checked(&mut file, Some(cancel))? != expected.sha256 {
        return Err(format!(
            "{relative} changed in the working folder since the run finished; nothing was imported"
        )
        .into());
    }
    Ok(file)
}
/// Extract into a new folder, hashing while writing. Returns the written files' hashes (relative to
/// `dest`); files are flushed later in one pass before publication.
fn extract(zip: &Path, dest: &Path, cancel: &AtomicBool) -> Result<Vec<fs::Entry>> {
    let _parent = fs::pin_dirs(zip.parent().ok_or("Missing ZIP parent")?)?;
    let file = fs::read(zip)?;
    let mut archive = zip::ZipArchive::new(file).map_err(err)?;
    if archive.len() > fs::MAX_FILES {
        return Err("ZIP exceeds 10,000 entries".into());
    }
    let mut entries = vec![];
    let mut names = std::collections::HashSet::new();
    let mut prefixes = HashMap::new();
    let mut total = 0u64;
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(err)?;
        let raw = std::str::from_utf8(entry.name_raw())
            .map_err(|_| "ZIP names must be valid UTF-8/ASCII")?;
        let path = fs::relative(raw)?;
        if entry.enclosed_name().is_none()
            || entry.is_symlink()
            || (!entry.is_dir() && !entry.is_file())
            || entry.unix_mode().is_some_and(|m| {
                let t = m & 0o170000;
                t != 0 && t != 0o100000 && t != 0o040000
            })
        {
            return Err("Unsafe ZIP path, link or special entry".into());
        }
        let name = path.to_string_lossy().replace('\\', "/");
        if !names.insert(name.to_lowercase()) {
            return Err("Duplicate or ambiguous ZIP entry".into());
        }
        let mut prefix = PathBuf::new();
        for c in path.components() {
            prefix.push(c);
            let original = prefix.to_string_lossy().into_owned();
            let key = original.to_lowercase();
            if prefixes.get(&key).is_some_and(|s| s != &original) {
                return Err("ZIP case/sanitized-name collision".into());
            }
            prefixes.insert(key, original);
        }
        total = total.checked_add(entry.size()).ok_or("ZIP size overflow")?;
        if total > fs::MAX_BYTES || entry.size() > fs::MAX_BYTES {
            return Err("ZIP exceeds 20 GiB expanded size".into());
        }
        entries.push((i, path, entry.is_dir(), entry.size()));
    }
    disk::create_dir(dest).map_err(err)?;
    let _dest = fs::pin_dirs(dest)?;
    let mut expanded = 0u64;
    let mut hashed = vec![];
    for (i, path, directory, size) in entries {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled; ZIP original retained".into());
        }
        let relative = path.to_string_lossy().replace('\\', "/");
        let target = dest.join(path);
        if directory {
            disk::create_dir_all(&target).map_err(err)?;
            continue;
        }
        disk::create_dir_all(target.parent().ok_or("Missing extraction parent")?).map_err(err)?;
        let _parents = fs::pin_dirs(target.parent().ok_or("Missing parent")?)?;
        let mut entry = archive.by_index(i).map_err(err)?;
        let mut dst = disk::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(err)?;
        let mut written = 0;
        let mut hash = Sha256::new();
        let mut buf = [0; 65536];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err("Cancelled; ZIP and partial extraction retained".into());
            }
            let n = entry.read(&mut buf).map_err(err)?;
            if n == 0 {
                break;
            }
            written += n as u64;
            expanded += n as u64;
            if written > size || expanded > fs::MAX_BYTES {
                return Err("ZIP expanded beyond declared limits".into());
            }
            hash.update(&buf[..n]);
            dst.write_all(&buf[..n]).map_err(err)?;
        }
        if written != size {
            return Err("ZIP entry size mismatch".into());
        }
        hashed.push(fs::Entry {
            relative,
            directory: false,
            bytes: size,
            sha256: hash.finalize().iter().map(|b| format!("{b:02x}")).collect(),
            identity: String::new(),
        });
    }
    Ok(hashed)
}
/// Write the import's genre and comment cleanup into one staged file. Returns whether the file
/// changed: with `replace` off, a file that already has a genre keeps it.
fn tag(
    path: &Path,
    identity: &str,
    genre: Option<&str>,
    replace: bool,
    clean: bool,
) -> Result<bool> {
    let _parent = fs::pin_dirs(path.parent().ok_or("Missing staged parent")?)?;
    let mut file = fs::writable_stage(path, identity)?;
    let mut parsed = lofty::probe::Probe::new(&mut file)
        .guess_file_type()
        .map_err(err)?
        .read()
        .map_err(err)?;
    let before = parsed.properties().clone();
    let genre = genre.filter(|_| {
        replace
            || !parsed
                .tags()
                .iter()
                .any(|t| t.genre().is_some_and(|g| !g.trim().is_empty()))
    });
    if genre.is_none() && !clean {
        return Ok(false);
    }
    if parsed.tags().is_empty() {
        parsed.insert_tag(lofty::tag::Tag::new(parsed.primary_tag_type()));
    }
    let types = parsed
        .tags()
        .iter()
        .map(|t| t.tag_type())
        .collect::<Vec<_>>();
    for tag_type in types {
        let tag = parsed.tag_mut(tag_type).ok_or("Source tag disappeared")?;
        if let Some(genre) = genre {
            tag.set_genre(genre.to_owned());
        }
        if clean {
            tag.remove_key(ItemKey::Comment);
        }
    }
    parsed
        .save_to(&mut file, WriteOptions::default())
        .map_err(err)?;
    file.seek(SeekFrom::Start(0)).map_err(err)?;
    let after = lofty::probe::Probe::new(&mut file)
        .guess_file_type()
        .map_err(err)?
        .read()
        .map_err(err)?;
    if before.sample_rate() != after.properties().sample_rate()
        || before.channels() != after.properties().channels()
        || (before.duration().as_secs_f64() - after.properties().duration().as_secs_f64()).abs()
            > 0.15
    {
        return Err("Tag round-trip changed audio properties".into());
    }
    if let Some(genre) = genre {
        if !after
            .tags()
            .iter()
            .any(|t| t.genre().is_some_and(|s| s == genre))
        {
            return Err("Written genre did not round-trip".into());
        }
    }
    if clean
        && after
            .tags()
            .iter()
            .any(|t| t.get_string(ItemKey::Comment).is_some())
    {
        return Err("Comment cleanup did not round-trip".into());
    }
    Ok(true)
}
pub fn execute(service: &Service, record: &mut ImportRecord, cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled before staging".into());
    }
    let id = record.job.id;
    let dest = validate(
        service,
        &record.review,
        record.working.as_ref(),
        &record.options,
    )?;
    let root = service.root(record.options.root_id)?;
    // Recovery copies (only made when tags are edited or sources are removed) stay in the profile.
    let stage_base = service.lib.profile.join("import-staging");
    crate::profile::reject_reparse(&stage_base)?;
    disk::create_dir_all(&stage_base).map_err(err)?;
    let stage = stage_base.join(id.to_string());
    disk::create_dir(&stage).map_err(err)?;
    service.update(id, |j| j.stage = Some(stage.clone()));
    service.journal(record)?;
    // The payload is copied once, onto the music root's volume, so publication is an atomic rename.
    let sibling = root
        .parent()
        .ok_or("Music root needs a staging parent")?
        .join(format!(".selecta-stage-{id}"));
    for r in service.lib.roots()? {
        if fs::within(&stage, Path::new(&r.path)) {
            return Err("Recovery staging must be outside watched roots".into());
        }
        if fs::within(&sibling, Path::new(&r.path)) {
            return Err("Publication staging would enter a watched root".into());
        }
    }
    let _sibling_parent = fs::pin_dirs(sibling.parent().ok_or("Missing publication parent")?)?;
    disk::create_dir(&sibling).map_err(err)?;
    service.update(id, |j| j.publication_stage = Some(sibling.clone()));
    service.journal(record)?;
    // Journals from before the genre was chosen explicitly took the destination's folder name.
    let legacy = record.options.genre_from_destination && record.options.genre.is_none();
    let genre = record.options.genre.clone().or_else(|| {
        legacy
            .then(|| dest.file_name()?.to_str().map(str::to_owned))
            .flatten()
            .filter(|g| !g.trim().is_empty())
    });
    let replace_genre = record.options.replace_genre || legacy;
    let retag = genre.is_some() || record.options.clean_comments;
    let is_zip = |e: &fs::Entry| {
        !e.directory
            && Path::new(&e.relative)
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("zip"))
    };
    let mut albums = vec![];
    for (n, source) in record.review.sources.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled before publication".into());
        }
        let payload = sibling.join(format!("album-{n}"));
        service.update(id, |j| j.phase = format!("Copying {}", source.label));
        let run = own_run(&record.review, record.working.as_ref(), source);
        let (originals, mut staged) = if source.zip {
            // Held open, a run's ZIP cannot be rewritten while it is checked and extracted.
            let _held = run
                .map(|w| unchanged_zip(w, &source.path, cancel))
                .transpose()?;
            let hashed = extract(&source.path, &payload, cancel)?;
            let staged = fs::with_hashes(fs::listing(&payload, cancel)?, &hashed)?;
            let files = staged.iter().filter(|e| !e.directory).count() as u64;
            service.update(id, |j| {
                j.total += files;
                j.progress += files;
            });
            (staged.clone(), staged)
        } else if let Some(run) = run {
            let entries = run.entries();
            let files = run.files.len() as u64;
            service.update(id, |j| j.total += files);
            fs::copy_known(&source.path, &payload, entries, cancel, &|| {
                service.update(id, |j| j.progress += 1);
            })?
        } else {
            let listed = fs::listing(&source.path, cancel)?;
            let files = listed.iter().filter(|e| !e.directory).count() as u64;
            service.update(id, |j| j.total += files);
            fs::copy_new(&source.path, &payload, listed, cancel, &|| {
                service.update(id, |j| j.progress += 1);
            })?
        };
        let program_zip = record.review.from_run.is_some() && originals.iter().any(is_zip);
        if program_zip {
            let mut hashed = staged.clone();
            for entry in originals.iter().filter(|e| is_zip(e)) {
                let zip = payload.join(&entry.relative);
                let expanded = zip.with_extension("");
                if expanded.exists() {
                    return Err("Program ZIP expansion collides with a new output directory; recovery copies retained".into());
                }
                let prefix = zip_stem(&entry.relative);
                hashed.extend(extract(&zip, &expanded, cancel)?.into_iter().map(|mut e| {
                    e.relative = format!("{prefix}/{}", e.relative);
                    e
                }));
            }
            staged = fs::with_hashes(fs::listing(&payload, cancel)?, &hashed)?;
        }
        if !staged.iter().any(|e| {
            !e.directory
                && library::scan::FORMATS.contains(
                    &Path::new(&e.relative)
                        .extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .as_str(),
                )
        }) {
            return Err(format!("{} contains no supported music extensions", source.label).into());
        }
        let removing =
            record.options.remove_sources && !source.zip && record.review.from_run.is_none();
        // The untouched source (folder or ZIP) already is the recovery copy, unless it is about to
        // be removed: only then keep a separate copy in the profile.
        let backup = stage.join(format!("original-{n}"));
        if removing {
            service.update(id, |j| {
                j.phase = format!("Keeping a recovery copy of {}", source.label)
            });
            fs::copy_tree(&payload, &backup, &staged, cancel)?;
        }
        let mut fallback = vec![];
        let mut tagged = std::collections::HashSet::new();
        if retag {
            service.update(id, |j| {
                j.phase = "Writing and verifying tags on staged copies".into()
            });
            for e in staged.iter().filter(|e| !e.directory) {
                if cancel.load(Ordering::Relaxed) {
                    return Err("Cancelled while staging; originals retained".into());
                }
                let relative = fs::relative(&e.relative)?;
                let p = payload.join(&relative);
                let ext = p
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_ascii_lowercase();
                if !library::scan::FORMATS.contains(&ext.as_str()) {
                    continue;
                }
                match tag(
                    &p,
                    &e.identity,
                    genre.as_deref(),
                    replace_genre,
                    record.options.clean_comments,
                ) {
                    Ok(true) => {
                        tagged.insert(e.relative.clone());
                    }
                    Ok(false) => {}
                    Err(error) => {
                        let _parent = fs::pin_dirs(p.parent().ok_or("Missing staged parent")?)?;
                        let mut target = fs::writable_stage(&p, &e.identity)?;
                        target.set_len(0).map_err(err)?;
                        target.seek(SeekFrom::Start(0)).map_err(err)?;
                        let kept = removing.then_some(backup.as_path());
                        restore(&mut target, source, &originals, kept, &e.relative)?;
                        drop(target);
                        if fs::hash(&p)? != e.sha256 {
                            return Err("Could not restore original bytes after tag failure".into());
                        }
                        fallback.push((e.relative.clone(), error));
                    }
                }
            }
        }
        if !fallback.is_empty() {
            service.update(id, |j| {
                j.warnings.extend(
                    fallback
                        .iter()
                        .map(|(file, reason)| format!("{file} kept original bytes: {reason}")),
                )
            });
        }
        // Untouched copies were hashed while copying; only files whose tags changed need a fresh read.
        let mut verified = staged;
        for e in verified.iter_mut().filter(|e| tagged.contains(&e.relative)) {
            let p = payload.join(fs::relative(&e.relative)?);
            let mut f = fs::read(&p)?;
            e.bytes = f.metadata().map_err(err)?.len();
            e.sha256 = fs::digest_checked(&mut f, Some(cancel))?;
        }
        albums.push((source.clone(), originals, payload, verified));
    }
    // One durability pass for everything staged, before any of it is published or a source removed.
    service.update(id, |j| j.phase = "Flushing staged files to disk".into());
    for (n, (source, originals, payload, verified)) in albums.iter().enumerate() {
        fs::flush(payload, verified)?;
        if record.options.remove_sources && !source.zip && record.review.from_run.is_none() {
            fs::flush(&stage.join(format!("original-{n}")), originals)?;
        }
    }
    service.update(id, |j| {
        j.phase = "Publishing into the destination folder".into()
    });
    service.journal(record)?;
    let _destination = fs::pin_dirs(&dest)?;
    for (source, _, payload, expected) in &albums {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled before next album publication; sources retained".into());
        }
        let flatten =
            record.review.from_run.is_some() && source.label.starts_with("Program output ");
        // Plan every rename before moving anything: new folders move whole, existing artist/genre
        // folders are merged into, and existing files or album folders are never touched.
        let mut moves = vec![];
        if flatten {
            for entry in disk::read_dir(payload).map_err(err)? {
                let entry = entry.map_err(err)?;
                plan_merge(
                    &entry.path(),
                    &dest.join(entry.file_name()),
                    &dest,
                    &mut moves,
                )?;
            }
        } else {
            plan_merge(payload, &dest.join(&source.label), &dest, &mut moves)?;
        }
        for (from, target) in moves {
            let relative = from
                .strip_prefix(payload)
                .map_err(err)?
                .to_string_lossy()
                .replace('\\', "/");
            let before = part_entries(expected, &relative);
            service.update(id, |j| j.planned.push(target.clone()));
            service.journal(record)?;
            fs::publish(&from, &target)?;
            service.update(id, |j| j.published.push(target.clone()));
            service.journal(record)?;
            // A same-volume rename moves no bytes: checking the shape is enough here.
            if !landed(&target, &before, cancel)? {
                return Err("Published verification failed; recovery copies retained".into());
            }
            service
                .lib
                .connect()?
                .execute(
                    "INSERT INTO import_publications(job_id,path,json) VALUES(?1,?2,?3)",
                    rusqlite::params![
                        id as i64,
                        target.to_string_lossy(),
                        serde_json::to_string(&before).map_err(err)?
                    ],
                )
                .map_err(err)?;
        }
        // Folders whose contents were merged elsewhere are now empty; remove only empty ones.
        let mut dirs: Vec<&fs::Entry> = expected.iter().filter(|e| e.directory).collect();
        dirs.sort_by_key(|e| std::cmp::Reverse(e.relative.matches('/').count()));
        for dir in dirs {
            let _ = disk::remove_dir(payload.join(&dir.relative));
        }
        let _ = disk::remove_dir(payload);
    }
    let _ = disk::remove_dir(&sibling);
    // Publication is durable in the journal before any explicitly requested source cleanup.
    service.update(record.job.id, |j| {
        j.phase = "Published and verified; cleaning selected folder sources".into()
    });
    service.journal(record)?;
    let mut keep_recovery = false;
    if record.options.remove_sources && record.review.from_run.is_none() {
        for (source, originals, _, _) in &albums {
            if !source.zip {
                if let Err(error) = fs::cleanup(&source.path, originals, cancel) {
                    keep_recovery = true;
                    service.update(record.job.id, |j| {
                        j.warnings.push(format!(
                            "{}: remaining originals retained: {error}",
                            source.label
                        ))
                    });
                }
            }
        }
    }
    // The recovery copies only protect the window before publication and source removal.
    // Once both verified cleanly they duplicate the whole album, so free them.
    // Deleting thousands of files is slow on Windows and nothing below needs it, so do it off-thread.
    if !keep_recovery {
        let stage = stage.clone();
        std::thread::spawn(move || {
            let _ = disk::remove_dir_all(&stage);
        });
    }
    // Asked for at review: the program's own copy in its working folder goes too, now that the
    // import is published and verified. Only what that run created, and only while unchanged.
    if !keep_recovery && record.options.remove_sources {
        if let (Some(run), Some(working)) = (record.review.from_run, &record.working) {
            service.update(record.job.id, |j| {
                j.phase = "Deleting the program's output from its working folder".into()
            });
            let published = service
                .data()?
                .jobs
                .iter()
                .find(|j| j.id == record.job.id)
                .map(|j| j.published.clone())
                .unwrap_or_default();
            match fs::remove_working(working, &published, cancel) {
                Ok(0) => {
                    if let Ok(mut d) = service.data() {
                        d.working.remove(&run);
                    }
                }
                Ok(kept) => service.update(record.job.id, |j| {
                    j.warnings.push(format!(
                        "{kept} item(s) in {} changed or are in use and were kept",
                        library::display_path(&working.folder)
                    ))
                }),
                Err(error) => service.update(record.job.id, |j| {
                    j.warnings.push(format!(
                        "Program output kept in its working folder: {error}"
                    ))
                }),
            }
        }
    }
    service.update(record.job.id, |j| {
        j.phase = "Indexing the published import".into()
    });
    // Coordinate with the existing library worker; avoid concurrent scans/writers.
    let waiting = std::time::Instant::now();
    let busy = loop {
        if let Some(busy) = service.lib.try_busy() {
            break busy;
        }
        if cancel.load(Ordering::Relaxed) || service.stop.load(Ordering::Relaxed) {
            return Err(
                "Published output retained; cancelled while waiting for the destination refresh"
                    .into(),
            );
        }
        if waiting.elapsed() >= std::time::Duration::from_secs(30) {
            service.update(record.job.id, |j| j.warnings.push("Published and verified. The library is still busy; rescan the destination root to finish indexing and Wishlist reconciliation.".into()));
            return Ok(());
        }
        service.update(record.job.id,|j|j.phase="Published and verified; waiting for the active scan before refresh and Wishlist reconciliation".into());
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    {
        service.lib.cancel.store(false, Ordering::Relaxed);
        service.update(record.job.id, |j| {
            j.phase = "Indexing newly published files; existing albums stay indexed".into()
        });
        let result =
            service
                .lib
                .refresh_import(record.options.root_id, &record.job.published, cancel);
        drop(busy);
        if let Err(error) = result {
            service.update(record.job.id, |j| {
                j.warnings
                    .push(format!("Published; root refresh needs retry: {error}"))
            });
        } else if let Err(error) = crate::discovery::shelf::reconcile_import(
            &service.lib,
            record.options.root_id,
            &record.job.published,
        ) {
            service.update(record.job.id, |j| {
                j.warnings
                    .push(format!("Wishlist reconciliation needs retry: {error}"))
            });
        }
    }
    Ok(())
}

fn zip_stem(relative: &str) -> String {
    Path::new(relative)
        .with_extension("")
        .to_string_lossy()
        .replace('\\', "/")
}
/// Write a staged file's original bytes back after a failed tag write: from the recovery copy when
/// the source will be removed, otherwise from the untouched source folder or ZIP itself. The caller
/// checks the restored hash, so a source that changed meanwhile fails the import safely.
fn restore(
    target: &mut disk::File,
    source: &Source,
    originals: &[fs::Entry],
    backup: Option<&Path>,
    relative: &str,
) -> Result<()> {
    let from_zip = |zip: &Path, name: &str, target: &mut disk::File| -> Result<()> {
        let _parent = fs::pin_dirs(zip.parent().ok_or("Missing ZIP parent")?)?;
        let mut archive = zip::ZipArchive::new(fs::read(zip)?).map_err(err)?;
        let mut entry = archive.by_name(name).map_err(err)?;
        std::io::copy(&mut entry, target).map_err(err)?;
        Ok(())
    };
    let from_file = |path: &Path, target: &mut disk::File| -> Result<()> {
        std::io::copy(&mut fs::read(path)?, target).map_err(err)?;
        Ok(())
    };
    if let Some(backup) = backup {
        from_file(&backup.join(fs::relative(relative)?), target)
    } else if source.zip {
        from_zip(&source.path, relative, target)
    } else if originals
        .iter()
        .any(|e| !e.directory && e.relative == relative)
    {
        from_file(&source.path.join(fs::relative(relative)?), target)
    } else {
        // A file expanded from a program ZIP: read it from that ZIP in the source.
        let (zip, inner) = originals
            .iter()
            .filter(|e| !e.directory)
            .find_map(|e| {
                let prefix = format!("{}/", zip_stem(&e.relative));
                relative
                    .strip_prefix(prefix.as_str())
                    .map(|inner| (e, inner))
            })
            .ok_or("No original found for a staged file")?;
        from_zip(
            &source.path.join(fs::relative(&zip.relative)?),
            inner,
            target,
        )
    }
}
/// Plan renames that add `from` at `target`. Missing targets move whole; an existing folder is
/// merged into only when the incoming folder is a container (artist/genre: no audio directly in it).
/// Existing files and existing album folders are never touched.
fn plan_merge(
    from: &Path,
    target: &Path,
    dest: &Path,
    moves: &mut Vec<(PathBuf, PathBuf)>,
) -> Result<()> {
    use std::os::windows::fs::MetadataExt;
    fs::component(&target.file_name().unwrap_or_default().to_string_lossy())?;
    let existing = match disk::symlink_metadata(target) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            moves.push((from.to_owned(), target.to_owned()));
            return Ok(());
        }
        other => other.map_err(err)?,
    };
    let shown = || {
        target
            .strip_prefix(dest)
            .unwrap_or(target)
            .to_string_lossy()
            .replace('\\', "/")
    };
    if !existing.is_dir()
        || existing.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || !from.is_dir()
    {
        return Err(format!(
            "Already in your library: {}. Nothing was overwritten; recovery copies retained.",
            shown()
        )
        .into());
    }
    if holds_audio(from)? {
        return Err(format!(
            "Album already in your library: {}. Nothing was overwritten; recovery copies retained.",
            shown()
        )
        .into());
    }
    for entry in disk::read_dir(from).map_err(err)? {
        let entry = entry.map_err(err)?;
        plan_merge(&entry.path(), &target.join(entry.file_name()), dest, moves)?;
    }
    Ok(())
}
fn holds_audio(dir: &Path) -> Result<bool> {
    for entry in disk::read_dir(dir).map_err(err)? {
        let p = entry.map_err(err)?.path();
        let ext = p
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        if p.is_file() && library::scan::FORMATS.contains(&ext.as_str()) {
            return Ok(true);
        }
    }
    Ok(false)
}
/// The slice of a verified payload inventory that one published child carries, in `publication_snapshot` form.
fn part_entries(all: &[fs::Entry], part: &str) -> Vec<fs::Entry> {
    if part.is_empty() {
        return all.to_vec();
    }
    if let Some(file) = all.iter().find(|e| !e.directory && e.relative == part) {
        return vec![fs::Entry {
            relative: String::new(),
            identity: String::new(),
            ..file.clone()
        }];
    }
    let prefix = format!("{part}/");
    all.iter()
        .filter_map(|e| {
            e.relative.strip_prefix(&prefix).map(|r| fs::Entry {
                relative: r.to_owned(),
                ..e.clone()
            })
        })
        .collect()
}
/// Same names, kinds and sizes at the target after the rename.
fn landed(target: &Path, expected: &[fs::Entry], cancel: &AtomicBool) -> Result<bool> {
    let actual = if target.is_dir() {
        fs::snapshot(target, cancel)?
    } else {
        vec![fs::Entry {
            relative: String::new(),
            directory: false,
            bytes: disk::metadata(target).map_err(err)?.len(),
            sha256: String::new(),
            identity: String::new(),
        }]
    };
    Ok(actual.len() == expected.len()
        && actual.iter().zip(expected).all(|(a, b)| {
            a.relative == b.relative && a.directory == b.directory && a.bytes == b.bytes
        }))
}
pub(super) fn publication_snapshot(path: &Path, cancel: &AtomicBool) -> Result<Vec<fs::Entry>> {
    if path.is_dir() {
        fs::inventory(path, cancel)
    } else {
        let file = fs::read(path)?;
        Ok(vec![fs::Entry {
            relative: String::new(),
            directory: false,
            bytes: file.metadata().map_err(err)?.len(),
            sha256: fs::digest_checked(&mut { file }, Some(cancel))?,
            identity: String::new(),
        }])
    }
}
