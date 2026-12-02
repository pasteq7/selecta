//! Explicit generated-data setup, never called on ordinary library browsing.
use super::*;
use std::{fs as disk, io::Write};
impl Service {
    pub fn prepare_fixtures(&self) -> Result<Review> {
        if self
            .lib
            .roots()?
            .iter()
            .any(|r| !fs::within(Path::new(&r.path), &self.lib.profile.join("generated")))
        {
            return Err("Use an isolated profile containing only generated roots".into());
        }
        {
            let d = self.data()?;
            if d.review.is_some()
                || d.chain.is_some()
                || d.jobs
                    .iter()
                    .any(|j| ["queued", "running", "importing"].contains(&j.state.as_str()))
            {
                return Err("Finish current activity/review before preparing fixtures".into());
            }
        }
        let generated = self.lib.profile.join("generated");
        crate::profile::reject_reparse(&generated)?;
        disk::create_dir_all(&generated).map_err(err)?;
        let root = generated.join("M3 Music");
        disk::create_dir_all(root.join("Ambient/Nested")).map_err(err)?;
        let known = self
            .lib
            .roots()?
            .iter()
            .any(|r| fs::key(Path::new(&r.path)) == fs::key(&root));
        if !known {
            self.lib.add_root(&root)?;
        }
        let incoming = generated.join(format!("M3 Incoming {}", self.id()));
        disk::create_dir(&incoming).map_err(err)?;
        let album = incoming.join("Generated Album 東京");
        disk::create_dir_all(album.join("Empty folder")).map_err(err)?;
        let wav = album.join("Tone.wav");
        let mut writer = hound::WavWriter::create(
            &wav,
            hound::WavSpec {
                channels: 1,
                sample_rate: 8000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .map_err(err)?;
        for n in 0..16000 {
            writer
                .write_sample(
                    ((n as f64 * 440. * std::f64::consts::TAU / 8000.).sin() * 300.) as i16,
                )
                .map_err(err)?;
        }
        writer.finalize().map_err(err)?;
        disk::write(
            album.join("cover.txt"),
            "Generated sidecar; preserve exactly.",
        )
        .map_err(err)?;
        let zip = incoming.join("Generated Archive.zip");
        let mut archive = zip::ZipWriter::new(disk::File::create(&zip).map_err(err)?);
        archive
            .start_file("Track.wav", zip::write::SimpleFileOptions::default())
            .map_err(err)?;
        archive
            .write_all(&disk::read(&wav).map_err(err)?)
            .map_err(err)?;
        archive
            .add_directory("Empty/", zip::write::SimpleFileOptions::default())
            .map_err(err)?;
        archive.finish().map_err(err)?;
        let helper = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .ok_or("Repository unavailable")?
            .join(".local/selecta-m3-helper.exe");
        if helper.is_file() {
            let cwd = incoming.join("Program working directory");
            disk::create_dir(&cwd).map_err(err)?;
            disk::copy(&wav, cwd.join("seed.wav")).map_err(err)?;
            disk::write(
                cwd.join("existing.txt"),
                "Existing file; exclude from handoff",
            )
            .map_err(err)?;
            let (exe, _) = self.choice(helper, "executable")?;
            let (dir, _) = self.choice(cwd, "directory")?;
            for mode in ["success", "fail", "slow", "success-next", "no-output"] {
                self.save_program(ProgramDraft {
                    id: None,
                    label: format!("M3 generated {mode}"),
                    executable_choice: Some(exe),
                    arguments: vec![
                        mode.into(),
                        "{url}".into(),
                        "{amazonUrl}".into(),
                        "C:\\A quoted path\\\"literal\"".into(),
                    ],
                    directory_choice: Some(dir),
                    selected_root: false,
                    root_id: None,
                    auto_open: matches!(mode, "success" | "success-next"),
                })?;
            }
        }
        self.sources(vec![album, zip], None)
    }
}
