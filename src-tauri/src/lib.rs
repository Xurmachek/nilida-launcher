mod commands;
mod game;
mod storage;

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::list_profiles,
            commands::create_profile,
            commands::update_profile,
            commands::delete_profile,
            game::list_versions,
            game::install_version,
            game::launch_profile,
            game::running_games,
            game::stop_game,
            game::search_mods,
            game::install_mod,
            game::list_mods,
            game::delete_mod,
            game::open_profile_folder,
            game::get_app_info,
        ])
        .build(tauri::generate_context!())
        .expect("error while running Nelida Launcher")
        .run(|_, _| {});
}
