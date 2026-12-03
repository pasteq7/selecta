/// Commands every build exposes. The scenario/verification commands exist only with the `harness` feature.
const COMMANDS: &[&str] = &[
    "foundation_info",
    "app_ready",
    "ui_watch",
    "mini_player",
    "window_icon",
    "discovery_status",
    "discovery_action",
    "transfer_status",
    "transfer_action",
    "enqueue_track",
    "library_roots",
    "choose_music_root",
    "start_library_job",
    "library_job",
    "cancel_library_job",
    "browse_library",
    "library_facets",
    "library_thumbnail",
    "play_library",
    "library_transport",
    "global_hotkeys",
    "equalizer_action",
    "library_player",
    "library_spectrum",
    "record_library_trace",
    "collection_action",
    "track_details",
    "track_lyrics",
    "save_personal",
    "enqueue_library",
    "queue_page",
    "edit_queue",
    "audio_devices",
    "locate_track",
    "update_status",
    "update_action",
];
const HARNESS_COMMANDS: &[&str] = &[
    "verification_info",
    "verification_run",
    "verification_scale_extra",
    "verification_phase",
    "verification_finish",
    "seed_fixture",
    "query_catalog",
    "transport",
    "player_status",
    "verify_m0",
];
fn main() {
    // Icon-only edits must rerun the Windows resource compiler in this build script.
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=icons/icon.png");
    let mut commands = COMMANDS.to_vec();
    if std::env::var_os("CARGO_FEATURE_HARNESS").is_some() {
        commands.extend_from_slice(HARNESS_COMMANDS);
    }
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(Box::leak(commands.into_boxed_slice())),
    ))
    .expect("Tauri build failed");
}
