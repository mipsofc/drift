fn main() {
    let manifest=tauri_build::AppManifest::new().commands(&["page_show","page_hide","page_drop","page_rect","page_back","page_forward","page_reload","page_state","shortcut_metadata","search_suggestions","page_capture","page_zoom","page_set_muted","page_print","page_set_volume","page_volume_state","import_bookmarks","drift_update_info","downloads_list","glyph_now_playing","glyph_control","extensions_list","extensions_install","extensions_install_webstore","extensions_remove","extensions_set_enabled","extensions_open_page","extensions_close_page","cookie_import_file","cookie_import_paste","cookie_import_confirm","cookie_import_cancel","cookie_backup"]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest)).expect("could not build Drift");
}
