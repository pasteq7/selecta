//! Generated media and isolated preferences; explicit native audio evidence.
use crate::{
    equalizer::{Action, Settings, State},
    library::{self, query},
    session::Session,
};
use serde_json::json;
use std::os::windows::process::CommandExt;
use std::{fs, path::PathBuf, process::Command};
fn root(label: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local/profiles")
        .join(format!(
            "eq-{label}-{}-{}",
            std::process::id(),
            library::now()
        ))
}
#[test]
fn equalizer_settings_are_independent_of_library_writer() {
    let root = root("persistence");
    let _profile = crate::profile::Profile::open(root.clone()).unwrap();
    let lib = library::Library::new(&root).unwrap();
    assert!(!State::load(&lib).unwrap().settings.enabled);
    let db = lib.connect().unwrap();
    db.execute_batch("BEGIN IMMEDIATE").unwrap();
    let mut state = State::default();
    state.settings.enabled = true;
    state.settings.bands = [6.; 10];
    state.save(&lib).unwrap();
    assert_eq!(State::load(&lib).unwrap().settings, state.settings);
    db.execute_batch("ROLLBACK").unwrap();
    let mut session = Session::new(PathBuf::from("not-started.exe"));
    session.restore(&lib).unwrap();
    assert!(session.snapshot().unwrap().equalizer_enabled);
    session
        .equalizer_action(
            &lib,
            Action::SavePreset {
                name: "Reference".into(),
            },
        )
        .unwrap();
    assert!(session
        .equalizer_action(
            &lib,
            Action::SavePreset {
                name: "reference".into()
            }
        )
        .is_err());
    assert_eq!(State::load(&lib).unwrap().presets.len(), 1);
    session
        .equalizer_action(
            &lib,
            Action::DeletePreset {
                name: "Reference".into(),
            },
        )
        .unwrap();
    assert!(State::load(&lib).unwrap().presets.is_empty());
    session
        .transport(&lib, crate::session::Action::Resume { enabled: false })
        .unwrap();
    let mut reopened = Session::new(PathBuf::from("not-started.exe"));
    reopened.restore(&lib).unwrap();
    assert!(
        reopened.snapshot().unwrap().equalizer_enabled,
        "EQ restores independently of queue resume"
    );
}
fn tone(path: &std::path::Path, rate: u32) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut wav = hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: 2,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for n in 0..rate * 3 {
        let value = ((n as f64 / rate as f64 * 1000. * std::f64::consts::TAU).sin() * 2000.) as i16;
        wav.write_sample(value).unwrap();
        wav.write_sample(value).unwrap();
    }
    wav.finalize().unwrap();
}
fn rms(path: &std::path::Path) -> f64 {
    let reader = hound::WavReader::open(path).unwrap();
    let spec = reader.spec();
    let samples: Vec<f64> = match spec.sample_format {
        hound::SampleFormat::Float => reader
            .into_samples::<f32>()
            .map(|v| v.unwrap() as f64)
            .collect(),
        hound::SampleFormat::Int => reader
            .into_samples::<i32>()
            .map(|v| v.unwrap() as f64 / 2_f64.powi(spec.bits_per_sample as i32 - 1))
            .collect(),
    };
    // mpv can prefill output before runtime commands. Measure the settled tail.
    let second = spec.sample_rate as usize * spec.channels as usize;
    let start = samples.len() - second;
    let end = samples.len() - second / 10;
    (samples[start..end].iter().map(|v| v * v).sum::<f64>() / (end - start) as f64).sqrt()
}
#[test]
#[ignore = "Explicit generated Windows mpv/WASAPI and PCM measurement"]
fn native_equalizer_audio_state_and_response() {
    use sha2::{Digest, Sha256};
    let root = root("native");
    let _profile = crate::profile::Profile::open(root.clone()).unwrap();
    let lib = library::Library::new(&root).unwrap();
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned();
    let binary = repo.join("src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe");
    let mut evidence = vec![];
    for rate in [8000, 44100, 48000, 96000] {
        let source = root.join(format!("generated/Reference/{rate}.wav"));
        tone(&source, rate);
        let before = Sha256::digest(fs::read(&source).unwrap());
        let modified = fs::metadata(&source).unwrap().modified().unwrap();
        let mut settings = Settings {
            enabled: true,
            preamp: -9.,
            auto_headroom: false,
            ..Settings::default()
        };
        settings.bands[5] = 6.;
        let output = root.join(format!("measured-{rate}.wav"));
        let result = Command::new(&binary)
            .args([
                "--no-config",
                "--load-scripts=no",
                "--video=no",
                "--ao=pcm",
                "--ao-pcm-waveheader=yes",
                "--volume=100",
                "--replaygain=no",
                "--audio-format=s16",
            ])
            .arg(format!("--ao-pcm-file={}", output.display()))
            .arg(format!("--af=lavfi=[{}]", settings.graph(rate as f64)))
            .arg(&source)
            .creation_flags(0x08000000)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let measured = 20. * (rms(&output) / rms(&source)).log10();
        let expected =
            settings.response(1000., rate as f64) + settings.effective_preamp(rate as f64);
        assert!(
            (measured - expected).abs() < 0.08,
            "{rate}: measured {measured} expected {expected}"
        );
        assert_eq!(before, Sha256::digest(fs::read(&source).unwrap()));
        assert_eq!(modified, fs::metadata(&source).unwrap().modified().unwrap());
        evidence.push(json!({"sampleRate":rate,"measuredDb":measured,"expectedDb":expected,"toleranceDb":0.08,"sourceUnchanged":true}));
        let combined = Settings {
            enabled: true,
            bands: [6.; 10],
            ..Settings::default()
        };
        let combined_output = root.join(format!("combined-{rate}.wav"));
        let result = Command::new(&binary)
            .args([
                "--no-config",
                "--load-scripts=no",
                "--video=no",
                "--ao=pcm",
                "--volume=100",
                "--replaygain=no",
                "--audio-format=s16",
            ])
            .arg(format!("--ao-pcm-file={}", combined_output.display()))
            .arg(format!("--af=lavfi=[{}]", combined.graph(rate as f64)))
            .arg(&source)
            .creation_flags(0x08000000)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let measured = 20. * (rms(&combined_output) / rms(&source)).log10();
        let expected =
            combined.response(1000., rate as f64) + combined.effective_preamp(rate as f64);
        assert!(
            (measured - expected).abs() < 0.08 && expected <= -0.999,
            "Combined {rate}: measured {measured} expected {expected}"
        );
        evidence.push(json!({"sampleRate":rate,"curve":"all-bands-plus-6-auto-headroom","measuredDb":measured,"expectedDb":expected,"toleranceDb":0.08}));
    }
    let live_pcm = root.join("live-command.wav");
    let mut pcm = crate::player::Player::start_pcm(
        &binary,
        &root.join("generated/Reference/48000.wav"),
        &live_pcm,
    )
    .unwrap();
    let mut live = Settings {
        enabled: true,
        preamp: -9.,
        auto_headroom: false,
        ..Settings::default()
    };
    live.bands[5] = -6.;
    pcm.equalizer(&live).unwrap();
    live.bands[5] = 6.;
    pcm.equalizer(&live).unwrap();
    pcm.volume(100.).unwrap();
    pcm.pause(false).unwrap();
    for _ in 0..200 {
        if pcm.get("eof-reached").unwrap().as_bool() == Some(true) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    pcm.shutdown().unwrap();
    let live_gain =
        20. * (rms(&live_pcm) / rms(&root.join("generated/Reference/48000.wav"))).log10();
    assert!(
        (live_gain + 3.).abs() < 0.08,
        "Runtime-command PCM measured {live_gain}, expected -3 dB"
    );
    lib.add_root(&root.join("generated/Reference")).unwrap();
    lib.scan(None).unwrap();
    let mut session = Session::new(binary.clone());
    let settings = Settings {
        enabled: true,
        bands: [3.; 10],
        ..Settings::default()
    };
    session
        .equalizer_action(
            &lib,
            Action::Apply {
                settings: settings.clone(),
            },
        )
        .unwrap();
    let snap = session
        .play(&lib, &query::Request::default(), false, None)
        .unwrap();
    assert!(snap.equalizer_enabled && snap.player.running && !snap.player.paused);
    assert_eq!(snap.player.output, "wasapi");
    let pid = snap.player.pid;
    let selection = snap.selection_id;
    for n in 0..15 {
        let mut update = settings.clone();
        update.bands[5] = n as f64 / 10.;
        session
            .equalizer_action(&lib, Action::Apply { settings: update })
            .unwrap();
    }
    let after = session.snapshot().unwrap();
    assert_eq!(after.player.pid, pid);
    assert_eq!(after.selection_id, selection);
    assert!(!after.player.paused);
    let filters = session.property_for_test("af");
    assert_eq!(filters.as_array().unwrap().len(), 1);
    assert_eq!(filters[0]["label"], "selecta-eq");
    session
        .transport(&lib, crate::session::Action::Pause {})
        .unwrap();
    let prior = session
        .equalizer_action(&lib, Action::Status)
        .unwrap()
        .settings;
    let writer = rusqlite::Connection::open(root.join("preferences.sqlite3")).unwrap();
    writer.execute_batch("BEGIN IMMEDIATE").unwrap();
    let mut unsaved = prior.clone();
    unsaved.bands[5] = 11.;
    assert!(session
        .equalizer_action(&lib, Action::Apply { settings: unsaved })
        .is_err());
    writer.execute_batch("ROLLBACK").unwrap();
    assert_eq!(
        session
            .equalizer_action(&lib, Action::Status)
            .unwrap()
            .settings,
        prior
    );
    assert!(
        session.property_for_test("af")[0]["params"]["graph"]
            .as_str()
            .unwrap()
            .contains("g=1.400000"),
        "Save failure restores previous filter graph"
    );
    assert!(session.snapshot().unwrap().player.paused);
    let disabled = Settings {
        enabled: false,
        ..settings.clone()
    };
    session
        .equalizer_action(&lib, Action::Apply { settings: disabled })
        .unwrap();
    assert!(session
        .property_for_test("af")
        .as_array()
        .unwrap()
        .is_empty());
    assert!(session.snapshot().unwrap().player.paused);
    session
        .equalizer_action(
            &lib,
            Action::Apply {
                settings: settings.clone(),
            },
        )
        .unwrap();
    session
        .transport(&lib, crate::session::Action::Next {})
        .unwrap();
    assert_eq!(session.property_for_test("af")[0]["label"], "selecta-eq");
    fs::create_dir_all(root.join("previews")).unwrap();
    let preview = root.join("previews/test.wav");
    tone(&preview, 48000);
    let local = session.snapshot().unwrap();
    session
        .catalog_preview(&lib, preview.clone(), "Generated clip".into())
        .unwrap();
    assert_eq!(session.property_for_test("af")[0]["label"], "selecta-eq");
    session
        .transport(&lib, crate::session::Action::Return {})
        .unwrap();
    assert_eq!(
        session.snapshot().unwrap().current.unwrap().id,
        local.current.unwrap().id
    );
    session
        .transport(&lib, crate::session::Action::Stop {})
        .unwrap();
    let mut restored = Session::new(binary);
    restored.restore(&lib).unwrap();
    let snap = restored.snapshot().unwrap();
    assert!(snap.equalizer_enabled && !snap.player.running && snap.player.paused);
    assert_eq!(
        restored
            .equalizer_action(&lib, Action::Status)
            .unwrap()
            .settings,
        settings
    );
    let report = json!({"passed":true,"measurements":evidence,"runtimeCommandMeasuredDb":live_gain,"liveAdjustments":15,"sameEngineAndQueue":true,"trueBypass":true,"trackChange":true,"catalogPreviewReturn":true,"pausedRestore":true,"profile":root,"qualification":"Generated PCM numeric measurement and real WASAPI engine; no physical headphone or listening attestation"});
    fs::write(
        root.join("equalizer-native.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    println!("{report}");
}

/// The parametric response the dialog draws (and auto headroom uses) matches what FFmpeg's
/// filters do to generated tones, for peaks and both shelves.
#[test]
fn parametric_model_matches_ffmpeg_output() {
    use crate::equalizer::{Filter, Kind, Mode};
    let root = root("parametric");
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned();
    let binary = repo.join("src-tauri/binaries/selecta-mpv-x86_64-pc-windows-msvc.exe");
    let rate = 48000u32;
    let settings = Settings {
        enabled: true,
        auto_headroom: false,
        preamp: -12.,
        mode: Mode::Parametric,
        filters: vec![
            Filter {
                kind: Kind::LowShelf,
                frequency: 120.,
                gain: 6.,
                q: 0.7,
            },
            Filter {
                kind: Kind::Peak,
                frequency: 2500.,
                gain: -5.,
                q: 1.8,
            },
            Filter {
                kind: Kind::HighShelf,
                frequency: 9000.,
                gain: 4.,
                q: 0.7,
            },
        ],
        ..Settings::default()
    };
    for frequency in [60., 250., 2500., 6000., 15000.] {
        let source = root.join(format!("tone-{frequency}.wav"));
        fs::create_dir_all(&root).unwrap();
        let mut wav = hound::WavWriter::create(
            &source,
            hound::WavSpec {
                channels: 2,
                sample_rate: rate,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for n in 0..rate * 2 {
            let v =
                ((n as f64 / rate as f64 * frequency * std::f64::consts::TAU).sin() * 4000.) as i16;
            wav.write_sample(v).unwrap();
            wav.write_sample(v).unwrap();
        }
        wav.finalize().unwrap();
        let output = root.join(format!("out-{frequency}.wav"));
        let result = Command::new(&binary)
            .args([
                "--no-config",
                "--load-scripts=no",
                "--video=no",
                "--ao=pcm",
                "--replaygain=no",
                "--audio-format=s16",
            ])
            .arg(format!("--ao-pcm-file={}", output.display()))
            .arg(format!("--af=lavfi=[{}]", settings.graph(rate as f64)))
            .arg(&source)
            .creation_flags(0x08000000)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let measured = 20. * (rms(&output) / rms(&source)).log10();
        let expected = settings.response(frequency, rate as f64) + settings.preamp;
        assert!(
            (measured - expected).abs() < 0.1,
            "{frequency} Hz: measured {measured} dB, model {expected} dB"
        );
    }
    let _ = fs::remove_dir_all(&root);
}
