fn main() {
    // Each command gets an `allow-<command>` permission, so capabilities/ can grant each window
    // only what it needs.
    let manifest = tauri_build::AppManifest::new().commands(&[
        "get_status",
        "get_settings",
        "set_settings",
        "set_shop_marks",
        "quit",
        "planner_chord_recording",
        "planner_gamedata",
        "art_manifest",
        "planner_state",
        "planner_edit",
        "planner_catalog",
        "planner_arrange",
        "planner_close",
        "planner_toggle",
        "planner_reset_spot",
        "planner_collab",
        "planner_collab_pick",
        "planner_done_list",
        "planner_done",
        "planner_board",
        "planner_snapshot",
        "stats_overview",
        "stats_builds",
        "stats_finishes",
        "stats_explore",
        "stats_table",
        "stats_fit",
        "stats_breakdown",
        "stats_emblem_split",
        "stats_collapse",
        "strip_resize",
        "collab_badge",
        "collab_card",
        "panel_changed",
        "perf_ui",
        "update_check",
        "update_install",
    ]);
    let attributes = tauri_build::Attributes::new().app_manifest(manifest);
    println!("cargo:rerun-if-changed=capabilities");
    tauri_build::try_build(attributes).expect("tauri build");
}
