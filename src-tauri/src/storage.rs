use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const APP_NAME: &str = "Nelida Launcher";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

fn vanilla() -> String {
    "vanilla".to_string()
}

fn default_ram() -> u32 {
    4096
}

fn default_nick() -> String {
    "Player".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default = "vanilla")]
    pub loader: String,
    #[serde(default)]
    pub loader_version: String,
    pub game_dir: String,
    #[serde(default)]
    pub java_path: String,
    #[serde(default = "default_ram")]
    pub ram_mb: u32,
    #[serde(default = "default_nick")]
    pub nick: String,
    #[serde(default)]
    pub installed: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileRequest {
    pub name: String,
    pub version: String,
    #[serde(default = "vanilla")]
    pub loader: String,
    #[serde(default)]
    pub loader_version: String,
    #[serde(default)]
    pub game_dir: String,
    #[serde(default)]
    pub java_path: String,
    #[serde(default = "default_ram")]
    pub ram_mb: u32,
    #[serde(default = "default_nick")]
    pub nick: String,
}

pub fn data_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("NelidaLauncher")
}

fn profiles_path() -> PathBuf {
    data_dir().join("profiles.json")
}

pub fn load_profiles() -> Result<Vec<Profile>, String> {
    let path = profiles_path();
    if !path.exists() {
        return Ok(Vec::new());
    }
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("Не удалось прочитать список сборок: {error}"))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("Файл списка сборок повреждён: {error}"))
}

pub fn save_profiles(profiles: &[Profile]) -> Result<(), String> {
    let path = profiles_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Не удалось создать каталог данных: {error}"))?;
    }
    let bytes = serde_json::to_vec_pretty(profiles)
        .map_err(|error| format!("Не удалось serialize список сборок: {error}"))?;
    std::fs::write(&path, bytes)
        .map_err(|error| format!("Не удалось сохранить список сборок: {error}"))
}

pub fn find_profile(id: &str) -> Result<Profile, String> {
    load_profiles()?
        .into_iter()
        .find(|profile| profile.id == id)
        .ok_or_else(|| "Сборка не найдена".to_string())
}

pub fn save_profile(profile: Profile) -> Result<Profile, String> {
    validate_profile(&profile)?;
    ensure_profile_dirs(&profile)?;
    let mut profiles = load_profiles()?;
    if let Some(existing) = profiles.iter_mut().find(|item| item.id == profile.id) {
        *existing = profile.clone();
    } else {
        profiles.push(profile.clone());
    }
    save_profiles(&profiles)?;
    Ok(profile)
}

pub fn delete_profile(id: &str) -> Result<(), String> {
    let mut profiles = load_profiles()?;
    let before = profiles.len();
    profiles.retain(|profile| profile.id != id);
    if profiles.len() == before {
        return Err("Сборка не найдена".to_string());
    }
    // Files are deliberately kept. This command only removes the launcher entry,
    // so a mistaken click cannot erase a player's worlds or installed files.
    save_profiles(&profiles)
}

fn new_id(name: &str) -> Result<String, String> {
    let mut slug: String = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    slug = slug.trim_matches('-').to_string();
    while slug.contains("--") {
        slug = slug.replace("--", "-");
    }
    if slug.is_empty() {
        slug = "instance".to_string();
    }
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("Системные часы недоступны: {error}"))?
        .as_nanos();
    Ok(format!("{slug}-{nonce}"))
}

fn normalize_game_dir(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("Укажите каталог игры".to_string());
    }
    let path = Path::new(value);
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|error| format!("Не удалось определить текущий каталог: {error}"))?
            .join(path)
    };
    Ok(absolute.to_string_lossy().to_string())
}

fn valid_version(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-' | '+'))
}

fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
}

fn valid_nick(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 16
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
}

pub fn validate_profile(profile: &Profile) -> Result<(), String> {
    if profile.name.trim().is_empty() {
        return Err("Название сборки не может быть пустым".to_string());
    }
    if !valid_id(&profile.id) {
        return Err("Некорректный идентификатор сборки".to_string());
    }
    if !valid_version(&profile.version) {
        return Err("Некорректная версия Minecraft".to_string());
    }
    if profile.loader != "vanilla" || !profile.loader_version.is_empty() {
        return Err("В этой сборке доступна только ванильная установка".to_string());
    }
    if !Path::new(&profile.game_dir).is_absolute() {
        return Err("Каталог игры должен быть абсолютным путём".to_string());
    }
    if !(512..=65_536).contains(&profile.ram_mb) {
        return Err("Объём памяти должен быть от 512 до 65536 МБ".to_string());
    }
    if !valid_nick(&profile.nick) {
        return Err("Ник должен содержать от 1 до 16 латинских букв, цифр или подчеркиваний".to_string());
    }
    Ok(())
}

pub fn profile_path(profile: &Profile) -> PathBuf {
    PathBuf::from(&profile.game_dir)
}

pub fn ensure_profile_dirs(profile: &Profile) -> Result<(), String> {
    let root = profile_path(profile);
    for directory in ["", "assets", "libraries", "mods", "saves", "logs", "versions", "natives"] {
        std::fs::create_dir_all(root.join(directory))
            .map_err(|error| format!("Не удалось создать каталог игры: {error}"))?;
    }
    Ok(())
}

pub fn create_profile(request: ProfileRequest) -> Result<Profile, String> {
    if request.loader != "vanilla" || !request.loader_version.is_empty() {
        return Err("В этой сборке доступна только ванильная установка".to_string());
    }
    let id = new_id(&request.name)?;
    let game_dir = if request.game_dir.trim().is_empty() {
        data_dir()
            .join("instances")
            .join(&id)
            .to_string_lossy()
            .to_string()
    } else {
        normalize_game_dir(&request.game_dir)?
    };
    let profile = Profile {
        id,
        name: request.name.trim().to_string(),
        version: request.version,
        loader: "vanilla".to_string(),
        loader_version: String::new(),
        game_dir,
        java_path: request.java_path,
        ram_mb: request.ram_mb,
        nick: request.nick,
        installed: false,
    };
    save_profile(profile)
}

pub fn update_profile(profile: Profile) -> Result<Profile, String> {
    let game_dir = normalize_game_dir(&profile.game_dir)?;
    save_profile(Profile { game_dir, ..profile })
}

pub fn safe_file_name(value: &str) -> Result<String, String> {
    if value.is_empty()
        || value == "."
        || value == ".."
        || value.contains('/')
        || value.contains('\\')
        || value.chars().any(|character| character.is_control())
    {
        return Err("Некорректное имя файла".to_string());
    }
    Ok(value.to_string())
}
