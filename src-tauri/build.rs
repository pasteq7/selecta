/// Commands the app exposes.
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
    "device_status",
    "device_action",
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
    "collection_action",
    "track_details",
    "track_lyrics",
    "save_personal",
    "enqueue_library",
    "queue_page",
    "queue_neighbour_art",
    "edit_queue",
    "audio_devices",
    "locate_track",
    "update_status",
    "update_action",
    "storage_status",
    "storage_action",
];
fn main() {
    // Icon-only edits must rerun the Windows resource compiler in this build script.
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=icons/icon.png");
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("Tauri build failed");
}
