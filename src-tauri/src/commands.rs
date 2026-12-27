use crate::storage::{self, Profile, ProfileRequest};

#[tauri::command]
pub fn list_profiles() -> Result<Vec<Profile>, String> {
    storage::load_profiles()
}

#[tauri::command]
pub fn create_profile(request: ProfileRequest) -> Result<Profile, String> {
    storage::create_profile(request)
}

#[tauri::command]
pub fn update_profile(profile: Profile) -> Result<Profile, String> {
    storage::update_profile(profile)
}

#[tauri::command]
pub fn delete_profile(profile_id: String) -> Result<(), String> {
    storage::delete_profile(&profile_id)
}
