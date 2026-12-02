use std::path::{Path, PathBuf};
pub fn wav(root: &Path) -> Result<PathBuf, String> {
    let dir = root.join("fixtures");
    crate::profile::reject_reparse(&dir)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("foundation.wav");
    crate::profile::reject_reparse(&path)?;
    if path.exists() {
        return Ok(path);
    }
    let temp = dir.join("foundation.partial");
    crate::profile::reject_reparse(&temp)?;
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&temp, spec).map_err(|e| e.to_string())?;
    for n in 0..48_000 * 30 {
        let t = n as f64 / 48_000.;
        let fade = (t / 0.1).min(1.) * ((30. - t) / 0.2).min(1.);
        let sample = ((t * 220. * std::f64::consts::TAU).sin() * 900. * fade) as i16;
        for _ in 0..2 {
            writer.write_sample(sample).map_err(|e| e.to_string())?;
        }
    }
    writer.finalize().map_err(|e| e.to_string())?;
    std::fs::rename(temp, &path).map_err(|e| e.to_string())?;
    Ok(path)
}
