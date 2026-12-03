use super::*;
impl Service {
    /// Move only verified, unchanged publications to same-volume recovery storage.
    #[cfg(test)]
    pub fn remove_imported(&self, id: u64) -> Result<()> {
        self.remove_imported_guarded(id, |_| Ok(()))
    }
    pub fn remove_imported_guarded<G>(
        &self,
        id: u64,
        before_move: impl FnOnce(&Job) -> Result<G>,
    ) -> Result<()> {
        if self
            .lib
            .busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err("Wait for the library job before removing imported content".into());
        }
        let result = self.remove_imported_inner(id, before_move);
        if let Err(error) = &result {
            let mut changed = false;
            self.update(id, |j| {
                if j.state == "removing" {
                    j.state = "interrupted".into();
                    j.error = Some(error.to_string());
                    changed = true;
                }
            });
            if changed {
                if let Ok(raw) = self.lib.connect().and_then(|db| {
                    db.query_row(
                        "SELECT json FROM import_jobs WHERE id=?",
                        [id as i64],
                        |r| r.get::<_, String>(0),
                    )
                    .map_err(err)
                }) {
                    if let Ok(mut record) = serde_json::from_str::<ImportRecord>(&raw) {
                        let _ = self.journal(&mut record);
                    }
                }
            }
        }
        self.lib.busy.store(false, Ordering::SeqCst);
        result
    }
    fn remove_imported_inner<G>(
        &self,
        id: u64,
        before_move: impl FnOnce(&Job) -> Result<G>,
    ) -> Result<()> {
        let raw: String = self
            .lib
            .connect()?
            .query_row(
                "SELECT json FROM import_jobs WHERE id=?",
                [id as i64],
                |r| r.get(0),
            )
            .map_err(err)?;
        let mut record: ImportRecord = serde_json::from_str(&raw).map_err(err)?;
        if record.job.state != "complete" || record.job.published.is_empty() {
            return Err("Only completed imports with verified publications can be removed".into());
        }
        if self.overview()?.chain.is_some() {
            return Err("Finish the active import/program chain first".into());
        }
        let root = self.root(record.options.root_id)?;
        let recovery = root
            .parent()
            .ok_or("No recovery parent")?
            .join(format!(".selecta-removed-{id}"));
        for r in self.lib.roots()? {
            if fs::within(&recovery, Path::new(&r.path)) {
                return Err("Recovery must stay outside music roots".into());
            }
        }
        let _root = fs::pin_dirs(&root)?;
        let _parent = fs::pin_dirs(recovery.parent().ok_or("No recovery parent")?)?;
        if recovery.exists() {
            return Err("Recovery directory already exists; inspect retained output first".into());
        }
        let cancel = AtomicBool::new(false);
        let db = self.lib.connect()?;
        for path in &record.job.published {
            let canonical = fs::canonical(path)?;
            if !fs::within(&canonical, &root) || canonical == root {
                return Err("Imported output escaped its selected root".into());
            }
            let saved:String=db.query_row("SELECT json FROM import_publications WHERE job_id=?1 AND path=?2",rusqlite::params![id as i64,path.to_string_lossy()],|r|r.get(0)).map_err(|_|"This older import has no verified removal snapshot; use Explorer to manage its files".to_owned())?;
            let expected: Vec<fs::Entry> = serde_json::from_str(&saved).map_err(err)?;
            if !fs::same_content(&expected, &imports::publication_snapshot(path, &cancel)?) {
                return Err("Imported content changed since publication. Nothing removed; inspect it in Explorer.".into());
            }
        }
        let playback_guard = before_move(&record.job)?;
        std::fs::create_dir(&recovery).map_err(err)?;
        // Journal the recovery path before the first move, including partial/interrupted recovery.
        self.update(id, |j| {
            j.state = "removing".into();
            j.phase = "Moving imported content to recovery storage".into();
            j.publication_stage = Some(recovery.clone());
        });
        self.journal(&mut record)?;
        for (n, path) in record.job.published.clone().iter().enumerate() {
            let target = recovery.join(format!(
                "{n}-{}",
                path.file_name()
                    .ok_or("Missing output name")?
                    .to_string_lossy()
            ));
            fs::publish(path, &target)?;
            self.update(id, |j| {
                j.warnings.push(format!(
                    "Removed from collection; recover at {}",
                    library::display_path(&target)
                ))
            });
            self.journal(&mut record)?;
        }
        drop(playback_guard);
        self.lib.scan(Some(record.options.root_id))?;
        self.update(id, |j| {
            j.state = "removed".into();
            j.phase = "Imported content removed from collection; recovery files retained".into();
        });
        self.journal(&mut record)?;
        Ok(())
    }
}
