use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use chrono::Utc;
use image::{GenericImage, GenericImageView, ImageFormat, RgbaImage};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::state::LauncherState;
use crate::{LauncherError, LauncherResult};
use oneclient_auth::MinecraftAccount;
use oneclient_common::domain::GameLoader;
use oneclient_common::paths;
use oneclient_mc::SkinVariant;
use oneclient_net::{RequestClient, download_verified};

pub const CSL_JAR_NAME: &str = "CustomSkinLoader_Universal-15.1.jar";
const CSL_JAR_URL: &str =
    "https://cdn.modrinth.com/data/idMHQ4n2/versions/yyYvYfZI/CustomSkinLoader_Universal-15.1.jar";
const CSL_JAR_SHA1: &str = "324e6921ecd576e44875981466e7f22170b6541a";
const CSL_MANAGED_MARKER: &str = ".amc-csl-managed";

/// Returns whether `file_name` is the launcher-provisioned CustomSkinLoader JAR for `game_dir`.
#[must_use]
pub fn is_managed_csl_mod(game_dir: &Path, file_name: &str) -> bool {
    file_name == CSL_JAR_NAME
        && game_dir
            .join("CustomSkinLoader")
            .join(CSL_MANAGED_MARKER)
            .is_file()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfficialCapePreset {
    pub id: &'static str,
    pub name: &'static str,
    pub texture_hash: &'static str,
    pub year_note: &'static str,
}

impl OfficialCapePreset {
    #[must_use]
    pub fn texture_url(&self) -> String {
        format!("https://textures.minecraft.net/texture/{}", self.texture_hash)
    }

    #[must_use]
    pub fn cache_file_name(&self) -> String {
        format!("{}.png", self.id)
    }
}

pub const OFFICIAL_CAPES: &[OfficialCapePreset] = &[
    OfficialCapePreset {
        id: "migrator",
        name: "Migrator",
        texture_hash: "2340c0e03dd24a11b15a8b33c2a7e9e32abb2051b2481d0ba7defd635ca7a933",
        year_note: "2021 Account Migration",
    },
    OfficialCapePreset {
        id: "pan",
        name: "Pan Cape",
        texture_hash: "28de4a81688ad18b49e735a273e086c18f1e3966956123ccb574034c06f5d336",
        year_note: "Pancape",
    },
    OfficialCapePreset {
        id: "vanilla",
        name: "Vanilla",
        texture_hash: "f9a76537647989f9a0b6d001e320dac591c359e9e61a31f4ce11c88f207f0ad4",
        year_note: "2022 Java & Bedrock",
    },
    OfficialCapePreset {
        id: "cherry_blossom",
        name: "Cherry Blossom",
        texture_hash: "afd553b39358a24edfe3b8a9a939fa5fa4faa4d9a9c3d6af8eafb377fa05c2bb",
        year_note: "2023 Mob Vote",
    },
    OfficialCapePreset {
        id: "15th_anniversary",
        name: "15th Anniversary",
        texture_hash: "cd9d82ab17fd92022dbd4a86cde4c382a7540e117fae7b9a2853658505a80625",
        year_note: "2024 Creeper",
    },
    OfficialCapePreset {
        id: "followers",
        name: "Follower's",
        texture_hash: "569b7f2a1d00d26f30efe3f9ab9ac817b1e6d35f4f3cfb0324ef2d328223d350",
        year_note: "2024 TikTok",
    },
    OfficialCapePreset {
        id: "purple_heart",
        name: "Purple Heart",
        texture_hash: "cb40a92e32b57fd732a00fc325e7afb00a7ca74936ad50d8e860152e482cfbde",
        year_note: "2024 Twitch",
    },
    OfficialCapePreset {
        id: "mcc_15th",
        name: "MCC 15th Year",
        texture_hash: "56c35628fe1c4d59dd52561a3d03bfa4e1a76d397c8b9c476c2f77cb6aebb1df",
        year_note: "2024 MCC Event",
    },
    OfficialCapePreset {
        id: "founders",
        name: "Founder's",
        texture_hash: "99aba02ef05ec6aa4d42db8ee43796d6cd50e4b2954ab29f0caeb85f96bf52a1",
        year_note: "MINECON Live 2019",
    },
    OfficialCapePreset {
        id: "menace",
        name: "Menace",
        texture_hash: "dbc21e222528e30dc88445314f7be6ff12d3aeebc3c192054fba7e3b3f8c77b1",
        year_note: "2025 Event",
    },
    OfficialCapePreset {
        id: "common",
        name: "Common",
        texture_hash: "5ec930cdd2629c8771655c60eebeb867b4b6559b0e6d3bc71c40c96347fa03f0",
        year_note: "2025 Drop",
    },
    OfficialCapePreset {
        id: "copper",
        name: "Copper",
        texture_hash: "5e6f3193e74cd16cdd6637d9bae5484e3a37ff2a14c2d157c659a07810b1bdca",
        year_note: "2025 Copper Drop",
    },
    OfficialCapePreset {
        id: "minecon_2011",
        name: "MINECON 2011",
        texture_hash: "953cac8b779fe41383e675ee2b86071a71658f2180f56fbce8aa315ea70e2ed6",
        year_note: "Las Vegas",
    },
    OfficialCapePreset {
        id: "minecon_2012",
        name: "MINECON 2012",
        texture_hash: "a2e8d97ec79100e90a75d369d1b3ba81273c4f82bc1b737e934eed4a854be1b6",
        year_note: "Paris",
    },
    OfficialCapePreset {
        id: "minecon_2013",
        name: "MINECON 2013",
        texture_hash: "153b1a0dfcbae953cdeb6f2c2bf6bf79943239b1372780da44bcbb29273131da",
        year_note: "Orlando",
    },
    OfficialCapePreset {
        id: "minecon_2015",
        name: "MINECON 2015",
        texture_hash: "b0cc08840700447322d953a02b965f1d65a13a603bf64b17c803c21446fe1635",
        year_note: "London",
    },
    OfficialCapePreset {
        id: "minecon_2016",
        name: "MINECON 2016",
        texture_hash: "e7dfea16dc83c97df01a12fabbd1216359c0cd0ea42f9999b6e97c584963e980",
        year_note: "Anaheim",
    },
];

#[must_use]
pub fn official_capes() -> &'static [OfficialCapePreset] {
    OFFICIAL_CAPES
}

#[must_use]
pub fn find_official_cape(id: &str) -> Option<&'static OfficialCapePreset> {
    OFFICIAL_CAPES.iter().find(|cape| cape.id == id)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedSkinEntry {
    pub id: String,
    pub name: String,
    pub file_name: String,
    pub variant: SkinVariant,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedCapeEntry {
    pub id: String,
    pub name: String,
    pub file_name: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClientSkinChoice {
    pub id: Option<String>,
    pub name: String,
    pub file_name: String,
    pub variant: SkinVariant,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClientCapeKind {
    OfficialPreset,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClientCapeChoice {
    pub kind: ClientCapeKind,
    pub id: String,
    pub name: String,
    pub file_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedMojangSkin {
    pub url: String,
    pub variant: SkinVariant,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedMojangCape {
    pub id: String,
    pub alias: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedOutfitEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub skin: Option<ClientSkinChoice>,
    #[serde(default)]
    pub mojang_skin: Option<SavedMojangSkin>,
    #[serde(default)]
    pub cape: Option<ClientCapeChoice>,
    #[serde(default)]
    pub mojang_cape: Option<SavedMojangCape>,
    #[serde(default)]
    pub favorite: bool,
    pub created_at: i64,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccountSkinSettings {
    #[serde(default)]
    pub client_skin: Option<ClientSkinChoice>,
    #[serde(default)]
    pub client_cape: Option<ClientCapeChoice>,
    #[serde(default)]
    pub active_outfit_id: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkinsState {
    #[serde(default)]
    pub accounts: HashMap<String, AccountSkinSettings>,
    #[serde(default)]
    pub saved_skins: Vec<SavedSkinEntry>,
    #[serde(default)]
    pub saved_capes: Vec<SavedCapeEntry>,
    #[serde(default)]
    pub saved_outfits: Vec<SavedOutfitEntry>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccountPreviewCosmetics {
    pub skin: Option<(bytes::Bytes, bool)>,
    pub cape: Option<bytes::Bytes>,
    pub settings: AccountSkinSettings,
}

#[must_use]
pub fn normalize_account_key(raw: &str) -> String {
    let trimmed = raw.trim();
    Uuid::parse_str(trimmed)
        .map(|u| u.hyphenated().to_string())
        .unwrap_or_else(|_| trimmed.to_ascii_lowercase())
}

fn skins_root_from(data_dir: &Path) -> PathBuf {
    data_dir.join("skins_capes")
}

fn skins_root() -> LauncherResult<PathBuf> {
    Ok(skins_root_from(&paths::data_dir()?))
}

async fn load_state_at(root: &Path) -> LauncherResult<SkinsState> {
    let path = root.join("state.json");
    if !path.exists() {
        return Ok(SkinsState::default());
    }
    let bytes = polyio::read(&path).await?;
    Ok(serde_json::from_slice(&bytes)?)
}

async fn save_state_at(root: &Path, state: &SkinsState) -> LauncherResult<()> {
    polyio::create_dir_all(root).await?;
    let path = root.join("state.json");
    let bytes = serde_json::to_vec_pretty(state)?;
    polyio::write_atomic(&path, &bytes).await?;
    Ok(())
}

pub async fn load_state() -> LauncherResult<SkinsState> {
    load_state_at(&skins_root()?).await
}

fn decode_cosmetic_image(bytes: &[u8], label: &str) -> LauncherResult<image::DynamicImage> {
    image::load_from_memory(bytes).map_err(|err| {
        LauncherError::SkinConfig(format!(
            "{label} must be a valid PNG, WebP, or JPEG image: {err}"
        ))
    })
}

pub fn validate_skin_png(png: &[u8]) -> LauncherResult<Vec<u8>> {
    let img = decode_cosmetic_image(png, "Skin")?;
    let (w, h) = img.dimensions();
    let valid = (w >= 64 && w <= 2048 && w % 64 == 0) && (w == h || w == h * 2);
    if !valid {
        return Err(LauncherError::SkinConfig(format!(
            "Unsupported skin dimensions {w}x{h} (expected 64x64, 64x32, or HD multiples like 128x128 / 256x256)"
        )));
    }
    let mut out = Cursor::new(Vec::new());
    img.to_rgba8()
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|err| LauncherError::SkinConfig(format!("Failed to encode skin PNG: {err}")))?;
    Ok(out.into_inner())
}

pub fn normalize_cape_png(png: &[u8]) -> LauncherResult<Vec<u8>> {
    let img = decode_cosmetic_image(png, "Cape")?;
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 || w > 2048 || h > 1024 || w <= h {
        return Err(LauncherError::SkinConfig(format!(
            "Unsupported cape dimensions {w}x{h} (expected 64x32, 22x17, 44x34, or up to 2048x1024 2:1 landscape texture)"
        )));
    }

    let is_standard_hd = w >= 64 && w <= 2048 && w == h * 2 && w % 2 == 0;
    let mut out = Cursor::new(Vec::new());
    if is_standard_hd {
        img.to_rgba8()
            .write_to(&mut out, ImageFormat::Png)
            .map_err(|err| {
                LauncherError::SkinConfig(format!("Failed to encode cape PNG: {err}"))
            })?;
        return Ok(out.into_inner());
    }

    let canvas_dims = [(64u32, 32u32), (128, 64), (256, 128), (512, 256), (1024, 512), (2048, 1024)]
        .into_iter()
        .find(|&(cw, ch)| w <= cw && h <= ch)
        .ok_or_else(|| {
            LauncherError::SkinConfig(format!(
                "Unsupported cape dimensions {w}x{h} (expected 64x32, 22x17, or 2:1 cape texture)"
            ))
        })?;

    let mut canvas = RgbaImage::new(canvas_dims.0, canvas_dims.1);
    canvas
        .copy_from(&img.to_rgba8(), 0, 0)
        .map_err(|err| LauncherError::SkinConfig(format!("Failed to normalize cape: {err}")))?;
    canvas
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|err| LauncherError::SkinConfig(format!("Failed to encode cape PNG: {err}")))?;
    Ok(out.into_inner())
}

pub async fn save_skin_png(
    name: String,
    png: &[u8],
    variant: SkinVariant,
) -> LauncherResult<SavedSkinEntry> {
    let root = skins_root()?;
    save_skin_png_at(&root, name, png, variant).await
}

async fn save_skin_png_at(
    root: &Path,
    name: String,
    png: &[u8],
    variant: SkinVariant,
) -> LauncherResult<SavedSkinEntry> {
    let normalized = validate_skin_png(png)?;
    let id = Uuid::new_v4().simple().to_string();
    let file_name = format!("{id}.png");
    let skins_dir = root.join("skins");
    polyio::create_dir_all(&skins_dir).await?;
    polyio::write_atomic(&skins_dir.join(&file_name), &normalized).await?;

    let mut state = load_state_at(root).await?;
    let clean_name = name.trim();
    let entry = SavedSkinEntry {
        id,
        name: if clean_name.is_empty() {
            "Custom Skin".to_string()
        } else {
            clean_name.to_string()
        },
        file_name,
        variant,
        created_at: Utc::now().timestamp(),
    };
    state.saved_skins.insert(0, entry.clone());
    save_state_at(root, &state).await?;
    Ok(entry)
}

pub async fn delete_saved_skin(skin_id: &str) -> LauncherResult<()> {
    let root = skins_root()?;
    let mut state = load_state_at(&root).await?;
    if let Some(pos) = state.saved_skins.iter().position(|s| s.id == skin_id) {
        let removed = state.saved_skins.remove(pos);
        let _ = polyio::remove_file(&root.join("skins").join(&removed.file_name)).await;
    }
    for acc in state.accounts.values_mut() {
        if acc
            .client_skin
            .as_ref()
            .and_then(|s| s.id.as_deref())
            == Some(skin_id)
        {
            acc.client_skin = None;
        }
    }
    save_state_at(&root, &state).await
}

pub async fn save_custom_cape_png(name: String, png: &[u8]) -> LauncherResult<SavedCapeEntry> {
    let root = skins_root()?;
    save_custom_cape_png_at(&root, name, png).await
}

async fn save_custom_cape_png_at(
    root: &Path,
    name: String,
    png: &[u8],
) -> LauncherResult<SavedCapeEntry> {
    let normalized = normalize_cape_png(png)?;
    let id = Uuid::new_v4().simple().to_string();
    let file_name = format!("{id}.png");
    let capes_dir = root.join("capes");
    polyio::create_dir_all(&capes_dir).await?;
    polyio::write_atomic(&capes_dir.join(&file_name), &normalized).await?;

    let mut state = load_state_at(root).await?;
    let clean_name = name.trim();
    let entry = SavedCapeEntry {
        id,
        name: if clean_name.is_empty() {
            "Custom Cape".to_string()
        } else {
            clean_name.to_string()
        },
        file_name,
        created_at: Utc::now().timestamp(),
    };
    state.saved_capes.insert(0, entry.clone());
    save_state_at(root, &state).await?;
    Ok(entry)
}

pub async fn delete_saved_cape(cape_id: &str) -> LauncherResult<()> {
    let root = skins_root()?;
    let mut state = load_state_at(&root).await?;
    if let Some(pos) = state.saved_capes.iter().position(|c| c.id == cape_id) {
        let removed = state.saved_capes.remove(pos);
        let _ = polyio::remove_file(&root.join("capes").join(&removed.file_name)).await;
    }
    for acc in state.accounts.values_mut() {
        if acc
            .client_cape
            .as_ref()
            .is_some_and(|c| c.kind == ClientCapeKind::Custom && c.id == cape_id)
        {
            acc.client_cape = None;
        }
    }
    save_state_at(&root, &state).await
}

pub async fn set_account_client_skin(
    account_uuid: &str,
    choice: Option<ClientSkinChoice>,
) -> LauncherResult<()> {
    let root = skins_root()?;
    let key = normalize_account_key(account_uuid);
    let mut state = load_state_at(&root).await?;
    state.accounts.entry(key).or_default().client_skin = choice;
    save_state_at(&root, &state).await
}

pub async fn ensure_official_cape_cached(
    client: &RequestClient,
    preset: &OfficialCapePreset,
) -> LauncherResult<Vec<u8>> {
    let root = skins_root()?;
    let cache_dir = root.join("official_capes");
    polyio::create_dir_all(&cache_dir).await?;
    let path = cache_dir.join(preset.cache_file_name());
    if path.exists()
        && let Ok(bytes) = polyio::read(&path).await
        && !bytes.is_empty()
    {
        return Ok(bytes);
    }

    let req = client
        .http()
        .get(preset.texture_url())
        .build()
        .map_err(|err| LauncherError::SkinConfig(format!("Invalid cape URL: {err}")))?;
    let response = client.send(req).await?;
    let status = response.status();
    if !status.is_success() {
        return Err(LauncherError::SkinConfig(format!(
            "Official cape download failed with HTTP {status}"
        )));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|err| LauncherError::SkinConfig(format!("Failed reading cape response: {err}")))?;
    let normalized = normalize_cape_png(&bytes)?;
    polyio::write_atomic(&path, &normalized).await?;
    Ok(normalized)
}

pub async fn set_account_client_cape_official(
    client: &RequestClient,
    account_uuid: &str,
    preset_id: &str,
) -> LauncherResult<()> {
    let preset = find_official_cape(preset_id).ok_or_else(|| {
        LauncherError::SkinConfig(format!("Unknown official cape preset '{preset_id}'"))
    })?;
    ensure_official_cape_cached(client, preset).await?;

    let root = skins_root()?;
    let key = normalize_account_key(account_uuid);
    let mut state = load_state_at(&root).await?;
    state.accounts.entry(key).or_default().client_cape = Some(ClientCapeChoice {
        kind: ClientCapeKind::OfficialPreset,
        id: preset.id.to_string(),
        name: preset.name.to_string(),
        file_name: preset.cache_file_name(),
    });
    save_state_at(&root, &state).await
}

pub async fn set_account_client_cape_custom(
    account_uuid: &str,
    cape_id: &str,
) -> LauncherResult<()> {
    let root = skins_root()?;
    let key = normalize_account_key(account_uuid);
    let mut state = load_state_at(&root).await?;
    let cape = state
        .saved_capes
        .iter()
        .find(|c| c.id == cape_id)
        .cloned()
        .ok_or_else(|| LauncherError::SkinConfig("Custom cape not found".to_string()))?;

    state.accounts.entry(key).or_default().client_cape = Some(ClientCapeChoice {
        kind: ClientCapeKind::Custom,
        id: cape.id,
        name: cape.name,
        file_name: cape.file_name,
    });
    save_state_at(&root, &state).await
}

pub async fn clear_account_client_cape(account_uuid: &str) -> LauncherResult<()> {
    let root = skins_root()?;
    let key = normalize_account_key(account_uuid);
    let mut state = load_state_at(&root).await?;
    if let Some(entry) = state.accounts.get_mut(&key) {
        entry.client_cape = None;
    }
    save_state_at(&root, &state).await
}

pub async fn read_saved_skin_bytes(file_name: &str) -> Option<Vec<u8>> {
    let root = skins_root().ok()?;
    polyio::read(&root.join("skins").join(file_name)).await.ok()
}

pub async fn read_saved_cape_bytes(kind: ClientCapeKind, file_name: &str) -> Option<Vec<u8>> {
    let root = skins_root().ok()?;
    let sub = match kind {
        ClientCapeKind::OfficialPreset => "official_capes",
        ClientCapeKind::Custom => "capes",
    };
    polyio::read(&root.join(sub).join(file_name)).await.ok()
}

pub async fn read_account_preview_cosmetics(
    account_uuid: &str,
) -> LauncherResult<AccountPreviewCosmetics> {
    let root = skins_root()?;
    let key = normalize_account_key(account_uuid);
    let state = load_state_at(&root).await?;
    let settings = state.accounts.get(&key).cloned().unwrap_or_default();

    let skin = if let Some(choice) = &settings.client_skin {
        polyio::read(&root.join("skins").join(&choice.file_name))
            .await
            .ok()
            .map(|bytes| (bytes::Bytes::from(bytes), choice.variant == SkinVariant::Slim))
    } else {
        None
    };

    let cape = if let Some(choice) = &settings.client_cape {
        let sub = match choice.kind {
            ClientCapeKind::OfficialPreset => "official_capes",
            ClientCapeKind::Custom => "capes",
        };
        polyio::read(&root.join(sub).join(&choice.file_name))
            .await
            .ok()
            .map(bytes::Bytes::from)
    } else {
        None
    };

    Ok(AccountPreviewCosmetics {
        skin,
        cape,
        settings,
    })
}

/// Provisions or cleans up client-side `CustomSkinLoader` skin/cape files inside an instance's game directory.
/// Sorts outfits with favorites first, then newest first, then case-insensitive name.
pub fn sort_outfits(outfits: &mut [SavedOutfitEntry]) {
    outfits.sort_by(|a, b| {
        (!a.favorite)
            .cmp(&!b.favorite)
            .then_with(|| b.created_at.cmp(&a.created_at))
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
}

/// Returns all saved outfits sorted for display and cycling.
#[must_use]
pub fn ordered_outfits(state: &SkinsState) -> Vec<SavedOutfitEntry> {
    let mut list = state.saved_outfits.clone();
    sort_outfits(&mut list);
    list
}

/// Returns whether a saved outfit matches an account's active skin and cape look.
#[must_use]
pub fn outfit_matches_account(
    outfit: &SavedOutfitEntry,
    settings: Option<&AccountSkinSettings>,
    mojang_skin_url: Option<&str>,
    mojang_cape_id: Option<&str>,
) -> bool {
    let cur_skin = settings.and_then(|s| s.client_skin.as_ref());
    let cur_cape = settings.and_then(|s| s.client_cape.as_ref());

    let skin_matches = match (&outfit.skin, cur_skin) {
        (Some(a), Some(b)) => a.id == b.id && a.file_name == b.file_name && a.variant == b.variant,
        (None, None) => match (&outfit.mojang_skin, mojang_skin_url) {
            (Some(ms), Some(url)) => ms.url == url,
            (Some(_), None) => false,
            (None, _) => true,
        },
        _ => false,
    };

    let cape_matches = match (&outfit.cape, cur_cape) {
        (Some(a), Some(b)) => a == b,
        (None, None) => match (&outfit.mojang_cape, mojang_cape_id) {
            (Some(mc), Some(id)) => mc.id == id,
            (None, None) => true,
            _ => false,
        },
        _ => false,
    };

    skin_matches && cape_matches
}

/// Finds the currently active outfit for `account_uuid` if it still matches active cosmetics.
#[must_use]
pub fn active_outfit_for_account<'a>(
    state: &'a SkinsState,
    account_uuid: &str,
    mojang_skin_url: Option<&str>,
    mojang_cape_id: Option<&str>,
) -> Option<&'a SavedOutfitEntry> {
    let key = normalize_account_key(account_uuid);
    let settings = state.accounts.get(&key);

    if let Some(active_id) = settings.and_then(|s| s.active_outfit_id.as_deref())
        && let Some(found) = state.saved_outfits.iter().find(|o| {
            o.id == active_id && outfit_matches_account(o, settings, mojang_skin_url, mojang_cape_id)
        })
    {
        return Some(found);
    }

    state
        .saved_outfits
        .iter()
        .find(|o| outfit_matches_account(o, settings, mojang_skin_url, mojang_cape_id))
}

/// Captures an account's current skin and cape selection into a named saved outfit.
pub async fn create_outfit_from_look(
    account_uuid: &str,
    name: &str,
    mojang_skin: Option<SavedMojangSkin>,
    mojang_cape: Option<SavedMojangCape>,
) -> LauncherResult<SavedOutfitEntry> {
    let root = skins_root()?;
    create_outfit_from_look_at(&root, account_uuid, name, mojang_skin, mojang_cape).await
}

pub async fn create_outfit_from_look_at(
    root: &Path,
    account_uuid: &str,
    name: &str,
    mojang_skin: Option<SavedMojangSkin>,
    mojang_cape: Option<SavedMojangCape>,
) -> LauncherResult<SavedOutfitEntry> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Outfit name cannot be empty",
        )
        .into());
    }

    let key = normalize_account_key(account_uuid);
    let mut state = load_state_at(root).await?;
    let current = state.accounts.get(&key).cloned().unwrap_or_default();

    let skin = current.client_skin.clone();
    let captured_mojang_skin = if skin.is_some() { None } else { mojang_skin };
    let cape = current.client_cape.clone();
    let captured_mojang_cape = if cape.is_some() { None } else { mojang_cape };

    let entry = SavedOutfitEntry {
        id: Uuid::new_v4().to_string(),
        name: trimmed.to_string(),
        skin,
        mojang_skin: captured_mojang_skin,
        cape,
        mojang_cape: captured_mojang_cape,
        favorite: false,
        created_at: Utc::now().timestamp(),
    };

    state.saved_outfits.insert(0, entry.clone());
    sort_outfits(&mut state.saved_outfits);
    state.accounts.entry(key).or_default().active_outfit_id = Some(entry.id.clone());
    save_state_at(root, &state).await?;
    Ok(entry)
}

/// Applies the client-side state of a saved outfit to `account_uuid` and returns the outfit entry.
pub async fn apply_outfit_local(
    account_uuid: &str,
    outfit_id: &str,
) -> LauncherResult<SavedOutfitEntry> {
    let root = skins_root()?;
    apply_outfit_local_at(&root, account_uuid, outfit_id).await
}

pub async fn apply_outfit_local_at(
    root: &Path,
    account_uuid: &str,
    outfit_id: &str,
) -> LauncherResult<SavedOutfitEntry> {
    let key = normalize_account_key(account_uuid);
    let mut state = load_state_at(root).await?;
    let outfit = state
        .saved_outfits
        .iter()
        .find(|o| o.id == outfit_id)
        .cloned()
        .ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "Outfit not found")
        })?;

    if let Some(skin) = &outfit.skin
        && let Some(sid) = &skin.id
        && !state.saved_skins.iter().any(|s| &s.id == sid)
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "The saved skin referenced by this outfit was removed",
        )
        .into());
    }

    if let Some(cape) = &outfit.cape
        && cape.kind == ClientCapeKind::Custom
        && !state.saved_capes.iter().any(|c| c.id == cape.id)
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "The custom cape referenced by this outfit was removed",
        )
        .into());
    }

    let account = state.accounts.entry(key).or_default();
    account.client_skin = outfit.skin.clone();
    account.client_cape = outfit.cape.clone();
    account.active_outfit_id = Some(outfit.id.clone());
    save_state_at(root, &state).await?;
    Ok(outfit)
}

/// Overwrites an existing saved outfit with the account's current skin and cape selection.
pub async fn update_outfit_from_look(
    account_uuid: &str,
    outfit_id: &str,
    mojang_skin: Option<SavedMojangSkin>,
    mojang_cape: Option<SavedMojangCape>,
) -> LauncherResult<SavedOutfitEntry> {
    let root = skins_root()?;
    update_outfit_from_look_at(&root, account_uuid, outfit_id, mojang_skin, mojang_cape).await
}

pub async fn update_outfit_from_look_at(
    root: &Path,
    account_uuid: &str,
    outfit_id: &str,
    mojang_skin: Option<SavedMojangSkin>,
    mojang_cape: Option<SavedMojangCape>,
) -> LauncherResult<SavedOutfitEntry> {
    let key = normalize_account_key(account_uuid);
    let mut state = load_state_at(root).await?;
    let current = state.accounts.get(&key).cloned().unwrap_or_default();

    let updated = {
        let Some(outfit) = state.saved_outfits.iter_mut().find(|o| o.id == outfit_id) else {
            return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "Outfit not found").into());
        };
        outfit.skin = current.client_skin.clone();
        outfit.mojang_skin = if outfit.skin.is_some() { None } else { mojang_skin };
        outfit.cape = current.client_cape.clone();
        outfit.mojang_cape = if outfit.cape.is_some() { None } else { mojang_cape };
        outfit.clone()
    };

    state.accounts.entry(key).or_default().active_outfit_id = Some(updated.id.clone());
    save_state_at(root, &state).await?;
    Ok(updated)
}

/// Renames a saved outfit.
pub async fn rename_outfit(outfit_id: &str, new_name: &str) -> LauncherResult<SavedOutfitEntry> {
    let root = skins_root()?;
    rename_outfit_at(&root, outfit_id, new_name).await
}

pub async fn rename_outfit_at(
    root: &Path,
    outfit_id: &str,
    new_name: &str,
) -> LauncherResult<SavedOutfitEntry> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Outfit name cannot be empty",
        )
        .into());
    }

    let mut state = load_state_at(root).await?;
    let updated = {
        let Some(outfit) = state.saved_outfits.iter_mut().find(|o| o.id == outfit_id) else {
            return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "Outfit not found").into());
        };
        outfit.name = trimmed.to_string();
        outfit.clone()
    };
    sort_outfits(&mut state.saved_outfits);
    save_state_at(root, &state).await?;
    Ok(updated)
}

/// Toggles the favorite flag on a saved outfit and keeps favorites sorted first.
pub async fn toggle_favorite_outfit(outfit_id: &str) -> LauncherResult<SavedOutfitEntry> {
    let root = skins_root()?;
    toggle_favorite_outfit_at(&root, outfit_id).await
}

pub async fn toggle_favorite_outfit_at(
    root: &Path,
    outfit_id: &str,
) -> LauncherResult<SavedOutfitEntry> {
    let mut state = load_state_at(root).await?;
    let updated = {
        let Some(outfit) = state.saved_outfits.iter_mut().find(|o| o.id == outfit_id) else {
            return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "Outfit not found").into());
        };
        outfit.favorite = !outfit.favorite;
        outfit.clone()
    };
    sort_outfits(&mut state.saved_outfits);
    save_state_at(root, &state).await?;
    Ok(updated)
}

/// Deletes a saved outfit and clears any active reference to it across accounts.
pub async fn delete_outfit(outfit_id: &str) -> LauncherResult<()> {
    let root = skins_root()?;
    delete_outfit_at(&root, outfit_id).await
}

pub async fn delete_outfit_at(root: &Path, outfit_id: &str) -> LauncherResult<()> {
    let mut state = load_state_at(root).await?;
    state.saved_outfits.retain(|o| o.id != outfit_id);
    for account in state.accounts.values_mut() {
        if account.active_outfit_id.as_deref() == Some(outfit_id) {
            account.active_outfit_id = None;
        }
    }
    save_state_at(root, &state).await?;
    Ok(())
}

/// Reads locally cached skin and cape bytes needed to render an outfit preview.
pub async fn read_outfit_local_preview_bytes(
    outfit: &SavedOutfitEntry,
) -> (Option<(Vec<u8>, SkinVariant)>, Option<Vec<u8>>) {
    let skin = match &outfit.skin {
        Some(choice) => read_saved_skin_bytes(&choice.file_name)
            .await
            .map(|bytes| (bytes, choice.variant.clone())),
        None => None,
    };
    let cape = match &outfit.cape {
        Some(choice) => read_saved_cape_bytes(choice.kind, &choice.file_name).await,
        None => None,
    };
    (skin, cape)
}

#[cfg(test)]
mod outfit_tests {
    use super::*;

    fn temp_root(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "amc-outfits-{label}-{}",
            Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn saves_switches_renames_favorites_and_deletes_outfits() {
        let root = temp_root("crud");
        let uid = "11111111-2222-3333-4444-555555555555";
        let skin_a = SavedSkinEntry {
            id: "skin-a".into(),
            name: "Knight".into(),
            file_name: "knight.png".into(),
            variant: SkinVariant::Classic,
            created_at: 10,
        };
        let cape_b = SavedCapeEntry {
            id: "cape-b".into(),
            name: "Gold Wing".into(),
            file_name: "gold.png".into(),
            created_at: 20,
        };
        let initial = SkinsState {
            accounts: HashMap::from([(
                uid.to_string(),
                AccountSkinSettings {
                    client_skin: Some(ClientSkinChoice {
                        id: Some("skin-a".into()),
                        name: "Knight".into(),
                        file_name: "knight.png".into(),
                        variant: SkinVariant::Classic,
                    }),
                    client_cape: Some(ClientCapeChoice {
                        kind: ClientCapeKind::OfficialPreset,
                        id: "migrator".into(),
                        name: "Migrator".into(),
                        file_name: "migrator.png".into(),
                    }),
                    active_outfit_id: None,
                },
            )]),
            saved_skins: vec![skin_a],
            saved_capes: vec![cape_b],
            saved_outfits: Vec::new(),
        };
        save_state_at(&root, &initial).await.unwrap();

        let first = create_outfit_from_look_at(&root, uid, "Combat Setup", None, None)
            .await
            .unwrap();
        assert_eq!(first.name, "Combat Setup");

        // Change account look to another cape, then save a second outfit.
        let mut mid = load_state_at(&root).await.unwrap();
        mid.accounts.get_mut(uid).unwrap().client_cape = Some(ClientCapeChoice {
            kind: ClientCapeKind::Custom,
            id: "cape-b".into(),
            name: "Gold Wing".into(),
            file_name: "gold.png".into(),
        });
        save_state_at(&root, &mid).await.unwrap();

        let second = create_outfit_from_look_at(&root, uid, "Gold Royalty", None, None)
            .await
            .unwrap();
        assert_ne!(first.id, second.id);

        // Favorite the first outfit -> ordered_outfits returns it first.
        let fav = toggle_favorite_outfit_at(&root, &first.id).await.unwrap();
        assert!(fav.favorite);

        // Switch back to the first outfit and verify account settings + active matcher.
        apply_outfit_local_at(&root, uid, &first.id).await.unwrap();
        let state = load_state_at(&root).await.unwrap();
        let active = active_outfit_for_account(&state, uid, None, None).unwrap();
        assert_eq!(active.id, first.id);

        // Manually changing client cape diverges from outfit -> active_outfit_for_account becomes None.
        let mut diverged = state.clone();
        diverged.accounts.get_mut(uid).unwrap().client_cape = None;
        assert!(active_outfit_for_account(&diverged, uid, None, None).is_none());

        let renamed = rename_outfit_at(&root, &second.id, "Royal Gold")
            .await
            .unwrap();
        assert_eq!(renamed.name, "Royal Gold");

        delete_outfit_at(&root, &first.id).await.unwrap();
        let after_del = load_state_at(&root).await.unwrap();
        assert_eq!(after_del.saved_outfits.len(), 1);
        assert!(after_del.accounts[uid].active_outfit_id.is_none());

        let _ = std::fs::remove_dir_all(&root);
    }
}

pub async fn sync_cluster_cosmetics(
    state: &LauncherState,
    cluster_id: i64,
    account: &MinecraftAccount,
) -> LauncherResult<()> {
    let cluster = state.clusters.get(cluster_id).await?;
    let global = state.settings.read().global_game_settings.clone();
    let profile = state.clusters.resolve_settings(&global, &cluster).await?;
    let custom_args = profile.launch_args.as_deref().unwrap_or_default();
    let mods_in_cluster = crate::game::uses_cluster_mods_folder(
        cluster.mc_loader,
        cluster.mc_loader_version.as_deref(),
        custom_args,
    );
    sync_cluster_cosmetics_with_layout(state, cluster_id, account, mods_in_cluster).await
}

/// Syncs client-side skin/cape files and installs CustomSkinLoader into the exact `mods` folder loaded by the cluster.
pub async fn sync_cluster_cosmetics_with_layout(
    state: &LauncherState,
    cluster_id: i64,
    account: &MinecraftAccount,
    mods_in_cluster: bool,
) -> LauncherResult<()> {
    let cluster = state.clusters.get(cluster_id).await?;
    let game_dir = cluster.game_dir()?;
    let cluster_mods_dir = paths::cluster_mods_dir(&cluster.folder_name)?;
    let shared_mods_dir = game_dir.join("mods");
    let target_mods_dir = if mods_in_cluster {
        &cluster_mods_dir
    } else {
        &shared_mods_dir
    };

    let root = skins_root()?;
    let key = normalize_account_key(&account.id.to_string());
    let skins_state = load_state_at(&root).await?;
    let settings = skins_state.accounts.get(&key).cloned().unwrap_or_default();

    let skin_bytes = if let Some(choice) = &settings.client_skin {
        polyio::read(&root.join("skins").join(&choice.file_name))
            .await
            .ok()
            .map(|bytes| (bytes, choice.variant.clone()))
    } else {
        None
    };

    let cape_bytes = if let Some(choice) = &settings.client_cape {
        let sub = match choice.kind {
            ClientCapeKind::OfficialPreset => "official_capes",
            ClientCapeKind::Custom => "capes",
        };
        polyio::read(&root.join(sub).join(&choice.file_name))
            .await
            .ok()
    } else {
        None
    };

    let active = skin_bytes.is_some() || cape_bytes.is_some();
    if mods_in_cluster && shared_mods_dir != *target_mods_dir {
        let stale_shared = shared_mods_dir.join(CSL_JAR_NAME);
        if stale_shared.exists() {
            let _ = polyio::remove_file(&stale_shared).await;
        }
    }

    if active {
        if matches!(
            cluster.mc_loader,
            GameLoader::Fabric | GameLoader::Forge | GameLoader::NeoForge | GameLoader::Quilt
        ) && !has_other_csl_jar(target_mods_dir).await
        {
            if let Some(cached_jar) = ensure_csl_cached(state).await? {
                polyio::create_dir_all(target_mods_dir).await?;
                let dest_jar = target_mods_dir.join(CSL_JAR_NAME);
                if !oneclient_net::matches_on_disk(&dest_jar, CSL_JAR_SHA1).await {
                    let bytes = polyio::read(&cached_jar).await?;
                    polyio::write_atomic(&dest_jar, &bytes).await?;
                }
                let marker_dir = game_dir.join("CustomSkinLoader");
                polyio::create_dir_all(&marker_dir).await?;
                polyio::write_atomic(&marker_dir.join(CSL_MANAGED_MARKER), b"amc").await?;
            }
        }
    } else if game_dir.join("CustomSkinLoader").join(CSL_MANAGED_MARKER).exists() {
        let _ = polyio::remove_file(&target_mods_dir.join(CSL_JAR_NAME)).await;
        let _ = polyio::remove_file(&shared_mods_dir.join(CSL_JAR_NAME)).await;
    }

    apply_csl_files_at(
        &game_dir,
        &account.username,
        skin_bytes
            .as_ref()
            .map(|(b, v)| (b.as_slice(), v.clone())),
        cape_bytes.as_deref(),
    )
    .await
}

async fn has_other_csl_jar(mods_dir: &Path) -> bool {
    let Ok(mut entries) = polyio::read_dir(mods_dir).await else {
        return false;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let lower = name.to_ascii_lowercase();
        if name.as_ref() != CSL_JAR_NAME
            && lower.contains("customskinloader")
            && lower.ends_with(".jar")
        {
            return true;
        }
    }
    false
}

async fn ensure_csl_cached(state: &LauncherState) -> LauncherResult<Option<PathBuf>> {
    let cache_path = paths::caches_dir()?.join("mods").join(CSL_JAR_NAME);
    if oneclient_net::matches_on_disk(&cache_path, CSL_JAR_SHA1).await {
        return Ok(Some(cache_path));
    }
    if let Some(parent) = cache_path.parent() {
        polyio::create_dir_all(parent).await?;
    }
    let expected = polyio::Checksum::sha1(CSL_JAR_SHA1);
    match download_verified(
        &state.services.requester,
        &state.services.events,
        CSL_JAR_URL,
        &cache_path,
        Some(&expected),
        0,
        None,
    )
    .await
    {
        Ok(()) => Ok(Some(cache_path)),
        Err(err) => {
            tracing::warn!("could not download CustomSkinLoader: {err}");
            Ok(None)
        }
    }
}

async fn apply_csl_files_at(
    game_dir: &Path,
    username: &str,
    skin: Option<(&[u8], SkinVariant)>,
    cape: Option<&[u8]>,
) -> LauncherResult<()> {
    let csl_dir = game_dir.join("CustomSkinLoader");
    let local_skins_dir = csl_dir.join("LocalSkin").join("skins");
    let local_capes_dir = csl_dir.join("LocalSkin").join("capes");
    let skin_path = local_skins_dir.join(format!("{username}.png"));
    let cape_path = local_capes_dir.join(format!("{username}.png"));

    if skin.is_none() && cape.is_none() {
        let _ = polyio::remove_file(&skin_path).await;
        let _ = polyio::remove_file(&cape_path).await;
        if csl_dir.join(CSL_MANAGED_MARKER).exists() {
            let _ = polyio::remove_file(&game_dir.join("mods").join(CSL_JAR_NAME)).await;
            let _ = polyio::remove_file(&csl_dir.join(CSL_MANAGED_MARKER)).await;
        }
        return Ok(());
    }

    polyio::create_dir_all(&local_skins_dir).await?;
    polyio::create_dir_all(&local_capes_dir).await?;

    match skin {
        Some((bytes, _)) => polyio::write_atomic(&skin_path, bytes).await?,
        None => {
            let _ = polyio::remove_file(&skin_path).await;
        }
    }

    match cape {
        Some(bytes) => polyio::write_atomic(&cape_path, bytes).await?,
        None => {
            let _ = polyio::remove_file(&cape_path).await;
        }
    }

    let model = match skin {
        Some((_, SkinVariant::Slim)) => "slim",
        Some((_, SkinVariant::Classic)) => "default",
        None => "auto",
    };

    let config = serde_json::json!({
        "enable": true,
        "enableDynamicSkull": true,
        "enableTransparentSkin": true,
        "enableCape": true,
        "forceLoadAllTextures": true,
        "enableLocalProfileCache": false,
        "forceDisableCache": true,
        "cacheExpiry": 1,
        "loadlist": [
            {
                "name": "LocalSkin",
                "type": "Legacy",
                "checkPNG": false,
                "skin": "LocalSkin/skins/{USERNAME}.png",
                "model": model,
                "cape": "LocalSkin/capes/{USERNAME}.png",
                "elytra": "LocalSkin/elytras/{USERNAME}.png"
            },
            {
                "name": "Mojang",
                "type": "MojangAPI",
                "apiRoot": "https://api.mojang.com/",
                "sessionRoot": "https://sessionserver.mojang.com/"
            }
        ]
    });
    polyio::write_atomic(
        &csl_dir.join("CustomSkinLoader.json"),
        &serde_json::to_vec_pretty(&config)?,
    )
    .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_png(w: u32, h: u32) -> Vec<u8> {
        let img = RgbaImage::from_pixel(w, h, image::Rgba([229, 181, 47, 255]));
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn validates_skins_and_normalizes_capes() {
        assert!(validate_skin_png(&test_png(64, 64)).is_ok());
        assert!(validate_skin_png(&test_png(64, 32)).is_ok());
        assert!(validate_skin_png(&test_png(256, 256)).is_ok());
        assert!(validate_skin_png(&test_png(512, 512)).is_ok());
        assert!(validate_skin_png(&test_png(32, 32)).is_err());

        let jpg_skin = {
            let img = RgbaImage::from_pixel(64, 64, image::Rgba([229, 181, 47, 255]));
            let mut out = Cursor::new(Vec::new());
            image::DynamicImage::ImageRgba8(img)
                .to_rgb8()
                .write_to(&mut out, ImageFormat::Jpeg)
                .unwrap();
            out.into_inner()
        };
        assert!(validate_skin_png(&jpg_skin).is_ok());

        let cape22 = normalize_cape_png(&test_png(22, 17)).unwrap();
        assert_eq!(
            image::load_from_memory(&cape22).unwrap().dimensions(),
            (64, 32)
        );
        let cape44 = normalize_cape_png(&test_png(44, 34)).unwrap();
        assert_eq!(
            image::load_from_memory(&cape44).unwrap().dimensions(),
            (128, 64)
        );
        let cape1024 = normalize_cape_png(&test_png(1024, 512)).unwrap();
        assert_eq!(
            image::load_from_memory(&cape1024).unwrap().dimensions(),
            (1024, 512)
        );
        assert!(normalize_cape_png(&test_png(64, 32)).is_ok());
        assert!(normalize_cape_png(&test_png(17, 17)).is_err());
    }

    #[tokio::test]
    async fn csl_writes_and_cleans_local_cosmetics() {
        let dir = polyio::testing::ScratchDir::new("csl-test");
        let skin = test_png(64, 64);
        let cape = test_png(64, 32);

        apply_csl_files_at(
            dir.path(),
            "Steve",
            Some((&skin, SkinVariant::Slim)),
            Some(&cape),
        )
        .await
        .unwrap();

        assert!(dir.path().join("CustomSkinLoader/LocalSkin/skins/Steve.png").exists());
        assert!(dir.path().join("CustomSkinLoader/LocalSkin/capes/Steve.png").exists());
        let cfg = String::from_utf8(
            polyio::read(&dir.path().join("CustomSkinLoader/CustomSkinLoader.json"))
                .await
                .unwrap(),
        )
        .unwrap();
        assert!(cfg.contains("\"type\": \"Legacy\""));
        assert!(cfg.contains("\"model\": \"slim\""));
        assert!(cfg.contains("\"forceLoadAllTextures\": true"));

        apply_csl_files_at(dir.path(), "Steve", None, None)
            .await
            .unwrap();
        assert!(!dir.path().join("CustomSkinLoader/LocalSkin/skins/Steve.png").exists());
        assert!(!dir.path().join("CustomSkinLoader/LocalSkin/capes/Steve.png").exists());
        assert!(!is_managed_csl_mod(dir.path(), CSL_JAR_NAME));

        std::fs::write(dir.path().join("CustomSkinLoader").join(CSL_MANAGED_MARKER), b"amc").unwrap();
        assert!(is_managed_csl_mod(dir.path(), CSL_JAR_NAME));
        assert!(!is_managed_csl_mod(dir.path(), "other.jar"));
    }
}
