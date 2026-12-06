fn main() {
    let manifest=tauri_build::AppManifest::new().commands(&["page_show","page_hide","page_drop","page_rect","page_back","page_forward","page_reload","page_state","shortcut_metadata","page_capture","page_zoom","page_set_muted","import_bookmarks","drift_update_info","downloads_list","glyph_now_playing","glyph_control"]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest)).expect("could not build Drift");
}
