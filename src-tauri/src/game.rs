use crate::storage::{
    find_profile, profile_path, safe_file_name, save_profile, APP_NAME, APP_VERSION,
};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use sha2::{Sha256, Sha512};
use std::collections::HashMap;
use std::path::{Component, Path};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use url::Url;

const MANIFEST_URL: &str = "https://launchermeta.mojang.com/mc/game/version_manifest_v2.json";
const MODRINTH_API: &str = "https://api.modrinth.com/v2";

static RUNNING: OnceLock<Mutex<HashMap<String, u32>>> = OnceLock::new();

fn running() -> &'static Mutex<HashMap<String, u32>> {
    RUNNING.get_or_init(|| Mutex::new(HashMap::new()))
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(format!("{APP_NAME}/{APP_VERSION}"))
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|error| format!("Не удалось инициализировать сеть: {error}"))
}

async fn get_json(url: &str) -> Result<Value, String> {
    let response = client()?
        .get(url)
        .send()
        .await
        .map_err(|error| format!("Не удалось получить данные с {url}: {error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("Сервер вернул HTTP {status}: {url}"));
    }
    response
        .json::<Value>()
        .await
        .map_err(|error| format!("Сервер вернул неправильный JSON: {error}"))
}

#[derive(Clone, Default)]
struct ExpectedHashes {
    sha1: Option<String>,
    sha256: Option<String>,
    sha512: Option<String>,
}

impl ExpectedHashes {
    fn from_json(value: &Value) -> Self {
        Self {
            sha1: value.get("sha1").and_then(Value::as_str).map(str::to_string),
            sha256: value.get("sha256").and_then(Value::as_str).map(str::to_string),
            sha512: value.get("sha512").and_then(Value::as_str).map(str::to_string),
        }
    }

    fn is_empty(&self) -> bool {
        self.sha1.is_none() && self.sha256.is_none() && self.sha512.is_none()
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut result = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        result.push_str(&format!("{byte:02x}"));
    }
    result
}

fn verify_bytes(bytes: &[u8], expected: &ExpectedHashes) -> Result<(), String> {
    if let Some(expected) = &expected.sha1 {
        let actual = hex(&Sha1::digest(bytes));
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(format!("Контрольная сумма SHA-1 не совпала: ожидалось {expected}, получено {actual}"));
        }
    }
    if let Some(expected) = &expected.sha256 {
        let actual = hex(&Sha256::digest(bytes));
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(format!("Контрольная сумма SHA-256 не совпала: ожидалось {expected}, получено {actual}"));
        }
    }
    if let Some(expected) = &expected.sha512 {
        let actual = hex(&Sha512::digest(bytes));
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(format!("Контрольная сумма SHA-512 не совпала: ожидалось {expected}, получено {actual}"));
        }
    }
    Ok(())
}

fn verify_file(path: &Path, expected: &ExpectedHashes) -> Result<bool, String> {
    if expected.is_empty() {
        return Ok(path.is_file());
    }
    let bytes = std::fs::read(path)
        .map_err(|error| format!("Не удалось прочитать {} для проверки: {error}", path.display()))?;
    match verify_bytes(&bytes, expected) {
        Ok(()) => Ok(true),
        Err(_) => Ok(false),
    }
}

async fn download(url: &str, destination: &Path, expected: ExpectedHashes) -> Result<(), String> {
    if destination.is_file() && verify_file(destination, &expected)? {
        return Ok(());
    }
    let response = client()?
        .get(url)
        .send()
        .await
        .map_err(|error| format!("Не удалось скачать файл с {url}: {error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("Скачивание не удалось: HTTP {status}: {url}"));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("Не удалось прочитать скачанный файл: {error}"))?;
    verify_bytes(&bytes, &expected)?;
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Не удалось создать каталог для файла: {error}"))?;
    }
    std::fs::write(destination, &bytes)
        .map_err(|error| format!("Не удалось сохранить {}: {error}", destination.display()))?;
    Ok(())
}

fn current_os() -> &'static str {
    match std::env::consts::OS {
        "macos" => "osx",
        "windows" => "windows",
        "linux" => "linux",
        other => other,
    }
}

fn current_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "x86" => "x86",
        "aarch64" => "arm64",
        "arm" => "arm",
        other => other,
    }
}

fn rule_matches(rule: &Value) -> bool {
    let Some(os) = rule.get("os") else {
        return true;
    };
    if let Some(name) = os.get("name").and_then(Value::as_str) {
        if name != current_os() {
            return false;
        }
    }
    if let Some(arch) = os.get("arch").and_then(Value::as_str) {
        if arch != current_arch() {
            return false;
        }
    }
    true
}

fn rules_allow(rules: Option<&Vec<Value>>) -> bool {
    let Some(rules) = rules else {
        return true;
    };
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    for rule in rules {
        if rule_matches(rule) {
            allowed = rule.get("action").and_then(Value::as_str) == Some("allow");
        }
    }
    allowed
}

fn safe_relative(value: &str) -> Result<String, String> {
    let path = Path::new(value);
    if value.is_empty()
        || path.is_absolute()
        || value.contains('\\')
        || path.components().any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(format!("Недопустимый относительный путь в метаданных: {value}"));
    }
    Ok(value.to_string())
}

fn maven_path(library: &Value) -> Option<String> {
    let name = library.get("name")?.as_str()?;
    let parts: Vec<&str> = name.split(':').collect();
    if parts.len() < 3 {
        return None;
    }
    let group = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    let classifier = parts.get(3).map(|value| format!("-{value}")).unwrap_or_default();
    Some(format!("{group}/{artifact}/{version}/{artifact}-{version}{classifier}.jar"))
}

async fn version_metadata(version: &str) -> Result<Value, String> {
    let manifest = get_json(MANIFEST_URL).await?;
    let entry = manifest
        .get("versions")
        .and_then(Value::as_array)
        .and_then(|versions| {
            versions.iter().find(|item| {
                item.get("id").and_then(Value::as_str) == Some(version)
            })
        })
        .ok_or_else(|| format!("Версия Minecraft {version} не найдена"))?;
    let url = entry
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| "В манифесте нет адреса версии".to_string())?;
    get_json(url).await
}

fn extract_natives(archive_path: &Path, destination: &Path) -> Result<(), String> {
    let file = std::fs::File::open(archive_path)
        .map_err(|error| format!("Не удалось открыть native-архив: {error}"))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|error| format!("Повреждён native-архив: {error}"))?;
    std::fs::create_dir_all(destination)
        .map_err(|error| format!("Не удалось создать каталог native-библиотек: {error}"))?;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("Не удалось прочитать native-архив: {error}"))?;
        let Some(relative) = entry.enclosed_name() else {
            continue;
        };
        if relative.starts_with("META-INF") {
            continue;
        }
        let output = destination.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&output)
                .map_err(|error| format!("Не удалось создать каталог native-библиотек: {error}"))?;
            continue;
        }
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("Не удалось создать каталог native-библиотек: {error}"))?;
        }
        let mut output_file = std::fs::File::create(&output)
            .map_err(|error| format!("Не удалось извлечь native-библиотеку: {error}"))?;
        std::io::copy(&mut entry, &mut output_file)
            .map_err(|error| format!("Не удалось извлечь native-библиотеку: {error}"))?;
    }
    Ok(())
}

async fn install_assets(game_dir: &Path, metadata: &Value) -> Result<(), String> {
    let Some(index) = metadata.get("assetIndex") else {
        return Ok(());
    };
    let index_id = index
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "В метаданных нет идентификатора assets".to_string())?;
    let index_url = index
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| "В метаданных нет адреса assets".to_string())?;
    let index_hashes = ExpectedHashes::from_json(index);
    let index_path = game_dir.join("assets").join("indexes").join(format!("{index_id}.json"));
    download(index_url, &index_path, index_hashes).await?;
    let bytes = std::fs::read(&index_path)
        .map_err(|error| format!("Не удалось прочитать assets index: {error}"))?;
    let index_json: Value = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Assets index повреждён: {error}"))?;
    let objects = index_json
        .get("objects")
        .and_then(Value::as_object)
        .ok_or_else(|| "Assets index не содержит объектов".to_string())?;
    for object in objects.values() {
        let hash = object
            .get("hash")
            .and_then(Value::as_str)
            .ok_or_else(|| "Объект assets не содержит хеш".to_string())?;
        if hash.len() != 40 || !hash.chars().all(|character| character.is_ascii_hexdigit()) {
            return Err("Assets index содержит неправильный хеш".to_string());
        }
        let destination = game_dir
            .join("assets")
            .join("objects")
            .join(&hash[..2])
            .join(hash);
        if destination.is_file() {
            continue;
        }
        let url = format!("https://resources.download.minecraft.net/{}/{}", &hash[..2], hash);
        let expected = ExpectedHashes {
            sha1: Some(hash.to_string()),
            ..ExpectedHashes::default()
        };
        download(&url, &destination, expected).await?;
    }
    Ok(())
}

#[tauri::command]
pub async fn list_versions() -> Result<Value, String> {
    let manifest = get_json(MANIFEST_URL).await?;
    Ok(manifest.get("versions").cloned().unwrap_or_else(|| json!([])))
}

#[tauri::command]
pub async fn install_version(profile_id: String) -> Result<String, String> {
    let mut profile = find_profile(&profile_id)?;
    if profile.loader != "vanilla" {
        return Err("Для этой сборки выбран неподдерживаемый loader".to_string());
    }
    let game_dir = profile_path(&profile);
    let metadata = version_metadata(&profile.version).await?;
    let version = profile.version.clone();
    let version_dir = game_dir.join("versions").join(&version);
    let client_info = metadata
        .pointer("/downloads/client")
        .ok_or_else(|| "Метаданные не содержат клиент Minecraft".to_string())?;
    let client_url = client_info
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| "Метаданные не содержат адрес клиента".to_string())?;
    let client_path = version_dir.join(format!("{version}.jar"));
    download(client_url, &client_path, ExpectedHashes::from_json(client_info)).await?;

    std::fs::write(
        game_dir.join("version.json"),
        serde_json::to_vec_pretty(&metadata).map_err(|error| error.to_string())?,
    )
    .map_err(|error| format!("Не удалось сохранить метаданные: {error}"))?;

    let mut library_paths = Vec::new();
    let native_token = match current_os() {
        "windows" => "natives-windows",
        "osx" => "natives-macos",
        _ => "natives-linux",
    };
    if let Some(libraries) = metadata.get("libraries").and_then(Value::as_array) {
        for library in libraries {
            if !rules_allow(library.get("rules").and_then(Value::as_array)) {
                continue;
            }
            if let Some(artifact) = library.pointer("/downloads/artifact") {
                if let Some(url) = artifact.get("url").and_then(Value::as_str) {
                    let relative = match artifact.get("path").and_then(Value::as_str) {
                        Some(path) => safe_relative(path)?,
                        None => maven_path(library).ok_or_else(|| "Не удалось определить путь библиотеки".to_string())?,
                    };
                    let destination = game_dir.join("libraries").join(&relative);
                    download(url, &destination, ExpectedHashes::from_json(artifact)).await?;
                    library_paths.push(relative);
                }
            }
            if let Some(classifiers) = library.pointer("/downloads/classifiers").and_then(Value::as_object) {
                if let Some((_, classifier)) = classifiers.iter().find(|(name, _)| name.contains(native_token)) {
                    if let Some(url) = classifier.get("url").and_then(Value::as_str) {
                        let relative = match classifier.get("path").and_then(Value::as_str) {
                            Some(path) => safe_relative(path)?,
                            None => maven_path(library).ok_or_else(|| "Не удалось определить путь native-библиотеки".to_string())?,
                        };
                        let archive = game_dir.join("libraries").join(relative);
                        download(url, &archive, ExpectedHashes::from_json(classifier)).await?;
                        extract_natives(&archive, &game_dir.join("natives").join(&version))?;
                    }
                }
            }
        }
    }
    std::fs::write(
        game_dir.join("libraries.json"),
        serde_json::to_vec(&library_paths).map_err(|error| error.to_string())?,
    )
    .map_err(|error| format!("Не удалось сохранить список библиотек: {error}"))?;
    install_assets(&game_dir, &metadata).await?;
    profile.installed = true;
    save_profile(profile)?;
    Ok(format!("Minecraft {version} установлен"))
}

fn substitute(input: &str, variables: &HashMap<String, String>) -> String {
    let mut result = input.to_string();
    for (name, value) in variables {
        result = result.replace(&format!("${{{name}}}"), value);
    }
    result
}

fn argument_values(item: &Value, variables: &HashMap<String, String>) -> Option<Vec<String>> {
    if let Some(value) = item.as_str() {
        return Some(vec![substitute(value, variables)]);
    }
    if !rules_allow(item.get("rules").and_then(Value::as_array)) {
        return None;
    }
    let value = item.get("value")?;
    if let Some(value) = value.as_str() {
        return Some(vec![substitute(value, variables)]);
    }
    value.as_array().map(|values| {
        values
            .iter()
            .filter_map(Value::as_str)
            .map(|value| substitute(value, variables))
            .collect()
    })
}

fn split_legacy(input: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    for character in input.chars() {
        match (quote, character) {
            (Some(active), current_character) if active == current_character => quote = None,
            (None, '\'' | '"') => quote = Some(character),
            (None, character) if character.is_whitespace() => {
                if !current.is_empty() {
                    result.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(character),
        }
    }
    if !current.is_empty() {
        result.push(current);
    }
    result
}

#[tauri::command]
pub fn launch_profile(profile_id: String) -> Result<String, String> {
    let profile = find_profile(&profile_id)?;
    if !profile.installed {
        return Err("Сначала установите Minecraft для этой сборки".to_string());
    }
    let game_dir = profile_path(&profile);
    let metadata_bytes = std::fs::read(game_dir.join("version.json"))
        .map_err(|_| "Метаданные версии не найдены; переустановите сборку".to_string())?;
    let metadata: Value = serde_json::from_slice(&metadata_bytes)
        .map_err(|error| format!("Метаданные версии повреждены: {error}"))?;
    let client_path = game_dir
        .join("versions")
        .join(&profile.version)
        .join(format!("{}.jar", profile.version));
    if !client_path.is_file() {
        return Err("Файл клиента не найден; переустановите сборку".to_string());
    }
    let library_paths: Vec<String> = std::fs::read(game_dir.join("libraries.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let separator = if cfg!(windows) { ";" } else { ":" };
    let mut classpath = vec![client_path.to_string_lossy().to_string()];
    for relative in library_paths {
        classpath.push(game_dir.join("libraries").join(relative).to_string_lossy().to_string());
    }
    let main_class = metadata
        .get("mainClass")
        .and_then(Value::as_str)
        .or_else(|| metadata.pointer("/arguments/mainClass").and_then(Value::as_str))
        .ok_or_else(|| "В метаданных не указан главный класс".to_string())?;
    let native_dir = game_dir.join("natives").join(&profile.version);
    let variables = HashMap::from([
        ("auth_player_name".to_string(), profile.nick.clone()),
        ("version_name".to_string(), profile.version.clone()),
        ("game_directory".to_string(), game_dir.to_string_lossy().to_string()),
        ("assets_root".to_string(), game_dir.join("assets").to_string_lossy().to_string()),
        ("game_assets".to_string(), game_dir.join("assets").to_string_lossy().to_string()),
        ("user_type".to_string(), "legacy".to_string()),
        ("auth_uuid".to_string(), "00000000-0000-0000-0000-000000000000".to_string()),
        ("auth_access_token".to_string(), "offline".to_string()),
        ("user_properties".to_string(), "{}".to_string()),
        ("clientid".to_string(), "nelida".to_string()),
        ("auth_xuid".to_string(), String::new()),
        ("version_type".to_string(), "release".to_string()),
        ("natives_directory".to_string(), native_dir.to_string_lossy().to_string()),
        ("launcher_name".to_string(), APP_NAME.to_string()),
        ("launcher_version".to_string(), APP_VERSION.to_string()),
        ("classpath_separator".to_string(), separator.to_string()),
        ("library_directory".to_string(), game_dir.join("libraries").to_string_lossy().to_string()),
        ("classpath".to_string(), classpath.join(separator)),
    ]);
    let java = if profile.java_path.trim().is_empty() {
        "java".to_string()
    } else {
        profile.java_path.clone()
    };
    let mut command = Command::new(java);
    command
        .arg(format!("-Xmx{}M", profile.ram_mb))
        .arg(format!("-Xms{}M", (profile.ram_mb / 4).max(512)))
        .arg(format!("-Djava.library.path={}", native_dir.display()));
    if let Some(jvm_args) = metadata.pointer("/arguments/jvm").and_then(Value::as_array) {
        for item in jvm_args {
            if let Some(values) = argument_values(item, &variables) {
                command.args(values);
            }
        }
    }
    command.arg("-cp").arg(classpath.join(separator)).arg(main_class);
    if let Some(game_args) = metadata.pointer("/arguments/game").and_then(Value::as_array) {
        for item in game_args {
            if let Some(values) = argument_values(item, &variables) {
                command.args(values);
            }
        }
    } else if let Some(legacy) = metadata.get("minecraftArguments").and_then(Value::as_str) {
        let substituted = substitute(legacy, &variables);
        command.args(split_legacy(&substituted));
    }
    let log_path = game_dir.join("logs").join("launcher-latest.log");
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
        .map_err(|error| format!("Не удалось открыть журнал игры: {error}"))?;
    let error_log = log.try_clone().map_err(|error| error.to_string())?;
    command
        .current_dir(&game_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(error_log));
    let mut child = command
        .spawn()
        .map_err(|error| format!("Не удалось запустить Java: {error}"))?;
    let pid = child.id();
    if let Ok(mut processes) = running().lock() {
        processes.insert(profile.id.clone(), pid);
    }
    let completed_id = profile.id.clone();
    thread::spawn(move || {
        let _ = child.wait();
        if let Ok(mut processes) = running().lock() {
            if processes.get(&completed_id) == Some(&pid) {
                processes.remove(&completed_id);
            }
        }
    });
    Ok(format!("Игра запущена (PID {pid})"))
}

#[tauri::command]
pub fn running_games() -> Vec<String> {
    running()
        .lock()
        .map(|processes| processes.keys().cloned().collect())
        .unwrap_or_default()
}

#[tauri::command]
pub fn stop_game(profile_id: String) -> Result<(), String> {
    let pid = running()
        .lock()
        .map_err(|_| "Не удалось проверить запущенную игру".to_string())?
        .get(&profile_id)
        .copied()
        .ok_or_else(|| "Эта сборка не запущена".to_string())?;
    let pid_text = pid.to_string();
    #[cfg(windows)]
    let result = Command::new("taskkill")
        .args(["/PID", pid_text.as_str(), "/T", "/F"])
        .status();
    #[cfg(not(windows))]
    let result = Command::new("kill")
        .args(["-TERM", pid_text.as_str()])
        .status();
    result.map_err(|error| format!("Не удалось остановить игру: {error}"))?;
    if let Ok(mut processes) = running().lock() {
        processes.remove(&profile_id);
    }
    Ok(())
}

#[tauri::command]
pub async fn search_mods(query: String) -> Result<Value, String> {
    let query = query.trim();
    if query.is_empty() || query.len() > 100 {
        return Err("Поисковый запрос должен содержать от 1 до 100 символов".to_string());
    }
    let mut url = Url::parse(&format!("{MODRINTH_API}/search"))
        .map_err(|error| format!("Некорректный адрес Modrinth: {error}"))?;
    url.query_pairs_mut()
        .append_pair("query", query)
        .append_pair("limit", "20");
    let result = get_json(url.as_str()).await?;
    Ok(result.get("hits").cloned().unwrap_or_else(|| json!([])))
}

#[tauri::command]
pub async fn install_mod(profile_id: String, project_id: String) -> Result<String, String> {
    let profile = find_profile(&profile_id)?;
    if project_id.trim().is_empty() || project_id.len() > 200 {
        return Err("Некорректный идентификатор проекта".to_string());
    }
    let mut url = Url::parse(&format!("{MODRINTH_API}/project"))
        .map_err(|error| error.to_string())?;
    url.path_segments_mut()
        .map_err(|_| "Не удалось сформировать адрес Modrinth".to_string())?
        .push(&project_id)
        .push("version");
    let versions = get_json(url.as_str()).await?;
    let versions = versions
        .as_array()
        .ok_or_else(|| "Modrinth вернул неправильный список версий".to_string())?;
    let version = versions
        .iter()
        .find(|version| {
            let game_matches = version
                .get("game_versions")
                .and_then(Value::as_array)
                .map(|games| games.iter().any(|game| game.as_str() == Some(profile.version.as_str())))
                .unwrap_or(false);
            let loader_matches = version
                .get("loaders")
                .and_then(Value::as_array)
                .map(|loaders| loaders.iter().any(|loader| loader.as_str() == Some("vanilla")))
                .unwrap_or(false);
            game_matches && loader_matches
        })
        .ok_or_else(|| format!("Для Minecraft {} нет версии мода с loader vanilla", profile.version))?;
    let files = version
        .get("files")
        .and_then(Value::as_array)
        .ok_or_else(|| "У версии мода нет файлов".to_string())?;
    let file = files
        .iter()
        .find(|file| {
            file.get("primary").and_then(Value::as_bool).unwrap_or(false)
                && file.get("url").and_then(Value::as_str).is_some_and(|url| url.contains(".jar"))
        })
        .or_else(|| {
            files.iter().find(|file| {
                file.get("url").and_then(Value::as_str).is_some_and(|url| url.contains(".jar"))
            })
        })
        .ok_or_else(|| "В выбранной версии мода нет JAR-файла".to_string())?;
    let file_url = file
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| "У файла мода нет адреса".to_string())?;
    let parsed = Url::parse(file_url).map_err(|error| format!("Некорректный адрес файла: {error}"))?;
    let url_name = parsed
        .path_segments()
        .and_then(|segments| segments.last())
        .unwrap_or("mod.jar");
    let file_name = safe_file_name(file.get("filename").and_then(Value::as_str).unwrap_or(url_name))?;
    let hashes = ExpectedHashes::from_json(file.get("hashes").unwrap_or(&Value::Null));
    let destination = profile_path(&profile).join("mods").join(file_name.clone());
    download(file_url, &destination, hashes).await?;
    Ok(file_name)
}

#[tauri::command]
pub fn list_mods(profile_id: String) -> Result<Vec<String>, String> {
    let profile = find_profile(&profile_id)?;
    let directory = profile_path(&profile).join("mods");
    let mut result = Vec::new();
    if directory.is_dir() {
        for entry in std::fs::read_dir(directory)
            .map_err(|error| format!("Не удалось прочитать каталог модов: {error}"))?
        {
            let entry = entry.map_err(|error| error.to_string())?;
            if !entry.file_type().map(|kind| kind.is_file()).unwrap_or(false) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".jar") || name.ends_with(".jar.disabled") {
                result.push(name);
            }
        }
    }
    result.sort();
    Ok(result)
}

#[tauri::command]
pub fn delete_mod(profile_id: String, file_name: String) -> Result<(), String> {
    let profile = find_profile(&profile_id)?;
    let file_name = safe_file_name(&file_name)?;
    if !file_name.ends_with(".jar") && !file_name.ends_with(".jar.disabled") {
        return Err("Можно удалять только JAR-файлы модов".to_string());
    }
    let path = profile_path(&profile).join("mods").join(file_name);
    std::fs::remove_file(path).map_err(|error| format!("Не удалось удалить мод: {error}"))
}

fn open_path(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let result = Command::new("explorer.exe").arg(path).spawn();
    #[cfg(target_os = "macos")]
    let result = Command::new("open").arg(path).spawn();
    #[cfg(target_os = "linux")]
    let result = Command::new("xdg-open").arg(path).spawn();
    result
        .map(|_| ())
        .map_err(|error| format!("Не удалось открыть каталог: {error}"))
}

#[tauri::command]
pub fn open_profile_folder(profile_id: String, mods: bool) -> Result<(), String> {
    let profile = find_profile(&profile_id)?;
    let path = if mods {
        profile_path(&profile).join("mods")
    } else {
        profile_path(&profile)
    };
    open_path(&path)
}

#[tauri::command]
pub fn get_app_info() -> Value {
    json!({ "name": APP_NAME, "version": APP_VERSION })
}
