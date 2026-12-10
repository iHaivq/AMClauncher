use std::cell::Cell;
use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use cargo_packager_updater::{Config, Error, Update, UpdaterBuilder, WindowsConfig, check_update};
use oneclient_common::constants::RELEASE_VERSION;
use oneclient_events::{Choice, EventBus, Prompt};
use oneclient_java::{HostArch, HostOs, HostTarget};
use oneclient_net::{NetConfig, RequestClient, ResponseNotifyOptions, download_verified};
use polyio::Checksum;
use serde::Deserialize;
use uuid::Uuid;

use crate::constants::{GITHUB_RELEASES_API_URL, RELEASES_URL, UPDATER_ENDPOINT, UPDATER_PUBKEY};
use crate::i18n::{t, tf};

pub const UPDATE_CHOICE_INSTALL: &str = "update.install";
const PROGRESS_STEP: u64 = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckOutcome {
    UpToDate(String),
    Available { version: String, url: String },
    Downloaded { version: String },
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvailableUpdate {
    pub version: String,
    pub url: String,
}

static AVAILABLE_UPDATE: Mutex<Option<AvailableUpdate>> = Mutex::new(None);

pub fn available_update() -> Option<AvailableUpdate> {
    AVAILABLE_UPDATE
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
}

fn set_available_update(update: Option<AvailableUpdate>) {
    if let Ok(mut guard) = AVAILABLE_UPDATE.lock() {
        *guard = update;
    }
}

enum UpdateAnswer {
    Install,
}

fn update_prompt(version: &str, self_install: bool) -> Prompt<UpdateAnswer> {
    let body = if self_install {
        tf("oneclient.updater.prompt.body", &[&version])
    } else {
        tf(
            "oneclient.updater.github_prompt.body",
            &[&version, &RELEASE_VERSION],
        )
    };
    let install_label = if self_install {
        t("oneclient.updater.prompt.install").to_string()
    } else {
        t("oneclient.common.download").to_string()
    };

    Prompt::new(t("oneclient.updater.available.title"), body)
        .option(
            Choice::primary(UPDATE_CHOICE_INSTALL, install_label),
            UpdateAnswer::Install,
        )
        .dismiss(t("oneclient.updater.prompt.not_now"))
}

pub fn cleanup_old_executable() {
    #[cfg(windows)]
    {
        if let Ok(exe) = std::env::current_exe() {
            let old = backup_exe_path(&exe);
            if old.is_file() {
                let _ = std::fs::remove_file(old);
            }
        }
    }
}

#[cfg(windows)]
fn backup_exe_path(exe: &Path) -> PathBuf {
    let mut os = exe.as_os_str().to_os_string();
    os.push(".old");
    PathBuf::from(os)
}

pub fn spawn_update_check(auto_install: bool, events: EventBus) {
    tokio::spawn(async move {
        if let Err(err) = run_check(auto_install, false, events).await {
            tracing::warn!("update check failed: {err:#}");
        }
    });
}

pub async fn check_for_updates_now(events: EventBus) -> UpdateCheckOutcome {
    match run_check(false, true, events).await {
        Ok(outcome) => outcome,
        Err(err) => {
            tracing::warn!("manual update check failed: {err:#}");
            UpdateCheckOutcome::Failed(err.to_string())
        }
    }
}

/// Debug-only drives the full auto-update UX
pub fn spawn_simulated_update() {
    tokio::spawn(async move {
        if let Err(err) = run_simulated_update().await {
            tracing::warn!("simulated update failed: {err:#}");
        }
    });
}

async fn run_simulated_update() -> anyhow::Result<()> {
    const FAKE_VERSION: &str = "9999.9999.9999";
    const FAKE_TOTAL: u64 = 48 * 1024 * 1024;

    let events = crate::launcher::state()?.services.events.clone();

    if events.ask(update_prompt(FAKE_VERSION, true)).await?.is_none() {
        tracing::info!("user declined simulated update");
        return Ok(());
    }

    let progress_id = Uuid::new_v4();
    let label = tf("oneclient.updater.downloading", &[&FAKE_VERSION]);

    let mut downloaded = 0u64;
    events.progress(progress_id, &label, downloaded, FAKE_TOTAL);
    while downloaded < FAKE_TOTAL {
        downloaded = (downloaded + PROGRESS_STEP * 8).min(FAKE_TOTAL);
        events.progress(progress_id, &label, downloaded, FAKE_TOTAL);
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }

    events.finish_progress(
        progress_id,
        t("oneclient.updater.finished.title"),
        tf("oneclient.updater.finished.body", &[&FAKE_VERSION]),
    );

    Ok(())
}

fn auto_update_disabled_by_env() -> bool {
    std::env::var_os("ONECLIENT_DISABLE_AUTOUPDATE")
        .is_some_and(|val| val.eq_ignore_ascii_case("1"))
}

fn has_packager_manifest() -> bool {
    UPDATER_ENDPOINT.is_some_and(|v| !v.trim().is_empty())
        && UPDATER_PUBKEY.is_some_and(|v| !v.trim().is_empty())
}

async fn run_check(
    auto_install: bool,
    manual: bool,
    events: EventBus,
) -> anyhow::Result<UpdateCheckOutcome> {
    if !manual && auto_update_disabled_by_env() {
        tracing::info!("update check skipped via ONECLIENT_DISABLE_AUTOUPDATE");
        return Ok(UpdateCheckOutcome::UpToDate(RELEASE_VERSION.to_string()));
    }

    if has_packager_manifest() {
        // `check_update` performs a blocking HTTP request so offload it to a thread pool
        let Some(update) = tokio::task::spawn_blocking(check_for_update).await?? else {
            tracing::info!("no update available");
            return Ok(UpdateCheckOutcome::UpToDate(RELEASE_VERSION.to_string()));
        };

        let version = update.version.clone();
        tracing::info!("update available: {version}");

        if !can_self_update_packager() {
            tracing::info!("install is not self-updatable (non-AppImage Linux); prompting manual update");
            let releases_url = RELEASES_URL
                .unwrap_or("https://github.com/iHaivq/AMClauncher/releases")
                .to_string();
            set_available_update(Some(AvailableUpdate {
                version: version.clone(),
                url: releases_url.clone(),
            }));
            if events.ask(update_prompt(&version, false)).await?.is_some() {
                crate::platform::open_url(&releases_url);
            } else {
                notify_manual_update(&events, &version, Some(&releases_url));
            }
            return Ok(UpdateCheckOutcome::Available {
                version,
                url: releases_url,
            });
        }

        if !auto_install && events.ask(update_prompt(&version, true)).await?.is_none() {
            tracing::info!("user postponed the update");
            return Ok(UpdateCheckOutcome::Available {
                version,
                url: RELEASES_URL
                    .unwrap_or("https://github.com/iHaivq/AMClauncher/releases")
                    .to_string(),
            });
        }

        download_and_install_packager(update, events).await?;
        return Ok(UpdateCheckOutcome::Downloaded { version });
    }

    check_github_updates(auto_install, manual, events).await
}

fn notify_manual_update(events: &EventBus, version: &str, url_override: Option<&str>) {
    let Some(releases_url) = url_override
        .or(RELEASES_URL)
        .filter(|url| !url.trim().is_empty())
    else {
        return;
    };
    events
        .notify(t("oneclient.updater.available.title"))
        .body(tf(
            "oneclient.updater.manual.body",
            &[&version, &releases_url],
        ))
        .link(releases_url)
        .send();
}

/// Debug-only shows the notify-only toast that non-self-updatable installs get
pub fn simulate_manual_update_toast() {
    match crate::launcher::state() {
        Ok(state) => notify_manual_update(&state.services.events, "9999.9999.9999", None),
        Err(err) => tracing::warn!("simulated update toast failed: {err:#}"),
    }
}

fn can_self_update_packager() -> bool {
    if cfg!(debug_assertions) {
        return false;
    }

    if !has_packager_manifest() || auto_update_disabled_by_env() {
        return false;
    }

    #[cfg(target_os = "linux")]
    {
        std::env::var_os("APPIMAGE").is_some()
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

fn check_for_update() -> anyhow::Result<Option<Update>> {
    let (Some(endpoint), Some(pubkey)) = (
        UPDATER_ENDPOINT.filter(|v| !v.trim().is_empty()),
        UPDATER_PUBKEY.filter(|v| !v.trim().is_empty()),
    ) else {
        return Ok(None);
    };

    let current: cargo_packager_updater::semver::Version = env!("CARGO_PKG_VERSION").parse()?;
    let config = Config {
        endpoints: vec![endpoint.parse()?],
        pubkey: pubkey.into(),
        // The NSIS installer recreates the desktop and start menu shortcuts on every passive
        // install unless told not to, which brings back a shortcut the user deleted
        windows: Some(WindowsConfig {
            installer_args: Some(vec!["/NS".into()]),
            ..Default::default()
        }),
    };

    if let Some(target) = native_update_target(HostTarget::CURRENT, HostTarget::native().arch) {
        let native = UpdaterBuilder::new(current.clone(), config.clone())
            .target(target)
            .build()?
            .check();
        match native {
            Err(Error::TargetNotFound(_)) => {
                tracing::info!(
                    target,
                    "release has no native build, keeping this architecture"
                );
            }
            result => return Ok(result?),
        }
    }

    Ok(check_update(current, config)?)
}

fn native_update_target(built_for: HostTarget, native: HostArch) -> Option<&'static str> {
    match (built_for.os, built_for.arch, native) {
        (HostOs::Windows, HostArch::X86_64, HostArch::Aarch64) => Some("windows-aarch64"),
        _ => None,
    }
}

#[derive(Debug, Clone, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PreStage {
    Alpha,
    Beta,
    Rc,
}

impl PreStage {
    fn rank(self) -> u8 {
        match self {
            Self::Alpha => 0,
            Self::Beta => 1,
            Self::Rc => 2,
        }
    }

    fn parse(raw: &str) -> Option<Self> {
        match raw {
            "alpha" | "a" => Some(Self::Alpha),
            "beta" | "b" => Some(Self::Beta),
            "rc" => Some(Self::Rc),
            _ => None,
        }
    }
}

impl Ord for PreStage {
    fn cmp(&self, other: &Self) -> Ordering {
        self.rank().cmp(&other.rank())
    }
}

impl PartialOrd for PreStage {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ReleaseVersion {
    major: u32,
    minor: u32,
    patch: u32,
    pre: Option<(PreStage, u32)>,
}

impl Ord for ReleaseVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => a.cmp(b),
            })
    }
}

impl PartialOrd for ReleaseVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn parse_numeric_triplet(raw: &str) -> Option<(u32, u32, u32)> {
    let mut parts = raw.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn parse_stage_suffix(raw: &str) -> Option<(PreStage, u32)> {
    let cleaned = raw.trim();
    if let Some((head, num)) = cleaned.split_once(['.', '-'])
        && let Some(stage) = PreStage::parse(head)
        && let Ok(n) = num.parse::<u32>()
    {
        return Some((stage, n));
    }
    if let Some(stage) = PreStage::parse(cleaned) {
        return Some((stage, 0));
    }
    for prefix in ["alpha", "beta", "rc"] {
        if let Some(rest) = cleaned.strip_prefix(prefix)
            && !rest.is_empty()
            && rest.chars().all(|c| c.is_ascii_digit())
            && let Some(stage) = PreStage::parse(prefix)
            && let Ok(n) = rest.parse::<u32>()
        {
            return Some((stage, n));
        }
    }
    None
}

fn strip_known_prefixes(raw: &str) -> String {
    let lower = raw
        .trim()
        .to_ascii_lowercase()
        .replace("[release]", " ")
        .replace("(release)", " ")
        .replace("[latest]", " ")
        .replace("(latest)", " ");
    let mut view = lower.trim_start();
    loop {
        if let Some(next) = [
            "amc launcher ",
            "amc-launcher-",
            "amc-launcher ",
            "amc-",
            "amc ",
            "release-",
            "release ",
            "version-",
            "version ",
            "ver-",
            "ver ",
        ]
        .iter()
        .find_map(|p| view.strip_prefix(p))
        {
            view = next.trim_start();
            continue;
        }
        if let Some(next) = view.strip_prefix('v')
            && next.chars().next().is_some_and(|c| c.is_ascii_digit())
        {
            view = next;
            continue;
        }
        break;
    }
    let mut cleaned = view.trim().to_string();
    for suffix in ["-release", " release", "-latest", " latest"] {
        if let Some(rest) = cleaned.strip_suffix(suffix) {
            cleaned = rest.trim().to_string();
        }
    }
    cleaned
}

fn split_stage_prefix(raw: &str) -> Option<(PreStage, &str)> {
    if let Some((stage_raw, ver_raw)) = raw.split_once(['-', '.', ' '])
        && let Some(stage) = PreStage::parse(stage_raw.trim())
    {
        let ver_trimmed = ver_raw.trim_start();
        if ver_trimmed.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            return Some((stage, ver_trimmed));
        }
    }
    for (prefix, stage) in [
        ("alpha", PreStage::Alpha),
        ("beta", PreStage::Beta),
        ("rc", PreStage::Rc),
    ] {
        if let Some(rest) = raw.strip_prefix(prefix) {
            let trimmed = rest.trim_start();
            if trimmed.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                return Some((stage, trimmed));
            }
        }
    }
    None
}

fn parse_patch_suffix(raw: &str) -> Option<(u32, Option<(PreStage, u32)>)> {
    let cleaned = raw.trim();
    let rest = cleaned.strip_prefix("patch")?.trim_start_matches([' ', '-', '.']);
    if rest.is_empty() {
        return None;
    }
    let (digits, trailing) = match rest.find(|c: char| !c.is_ascii_digit()) {
        Some(idx) => (&rest[..idx], Some(rest[idx..].trim_start_matches([' ', '-']))),
        None => (rest, None),
    };
    let patch_num = digits.parse::<u32>().ok()?;
    let pre = trailing.filter(|s| !s.is_empty()).and_then(parse_stage_suffix);
    Some((patch_num, pre))
}

fn parse_release_version(raw: &str) -> Option<ReleaseVersion> {
    let s = strip_known_prefixes(raw);

    if let Some((stage, ver_raw)) = split_stage_prefix(&s) {
        let (ver_main, pre_num) = if let Some((num_part, suffix)) = ver_raw.split_once(['-', ' ']) {
            let n = suffix.trim().parse::<u32>().unwrap_or(0);
            (num_part.trim(), n)
        } else {
            (ver_raw, 0)
        };
        let (major, minor, patch) = parse_numeric_triplet(ver_main)?;
        return Some(ReleaseVersion {
            major,
            minor,
            patch,
            pre: Some((stage, pre_num)),
        });
    }

    let (num_part, suffix_part) = if let Some((left, right)) = s.split_once(['-', ' ']) {
        (left.trim(), Some(right.trim()))
    } else {
        (s.as_str(), None)
    };
    let (major, minor, mut patch) = parse_numeric_triplet(num_part)?;
    let mut pre = None;
    if let Some(right) = suffix_part {
        if let Some((patch_num, patch_pre)) = parse_patch_suffix(right) {
            patch = patch.max(patch_num);
            pre = patch_pre;
        } else {
            pre = parse_stage_suffix(right);
        }
    }
    Some(ReleaseVersion {
        major,
        minor,
        patch,
        pre,
    })
}

fn current_release_version() -> ReleaseVersion {
    parse_release_version(RELEASE_VERSION)
        .or_else(|| parse_release_version(env!("CARGO_PKG_VERSION")))
        .unwrap_or(ReleaseVersion {
            major: 1,
            minor: 0,
            patch: 0,
            pre: None,
        })
}

fn select_github_release<'a>(
    releases: &'a [GithubRelease],
    current: &ReleaseVersion,
) -> Option<(&'a GithubRelease, ReleaseVersion)> {
    releases
        .iter()
        .filter(|rel| !rel.draft)
        .filter_map(|rel| {
            let parsed = parse_release_version(&rel.tag_name)
                .or_else(|| parse_release_version(&rel.name))?;
            (parsed > *current).then_some((rel, parsed))
        })
        .max_by(|(_, a), (_, b)| a.cmp(b))
}

fn is_allowed_github_url(raw: &str) -> bool {
    let Ok(url) = url::Url::parse(raw) else {
        return false;
    };
    if url.scheme() != "https" {
        return false;
    }
    matches!(
        url.host_str(),
        Some(
            "github.com"
                | "api.github.com"
                | "objects.githubusercontent.com"
                | "release-assets.githubusercontent.com"
        )
    )
}

fn arch_matches(name_lower: &str, arch: HostArch) -> bool {
    let is_arm64 = name_lower.contains("aarch64") || name_lower.contains("arm64");
    match arch {
        HostArch::Aarch64 => is_arm64,
        HostArch::X86_64 => !is_arm64,
        HostArch::X86 => !is_arm64 && (name_lower.contains("x86") || name_lower.contains("32")),
        HostArch::Arm => !is_arm64 && name_lower.contains("arm"),
    }
}

fn select_release_asset(
    release: &GithubRelease,
    os: HostOs,
    arch: HostArch,
    is_appimage: bool,
) -> Option<&GithubAsset> {
    let candidates: Vec<&GithubAsset> = release
        .assets
        .iter()
        .filter(|a| is_allowed_github_url(&a.browser_download_url))
        .collect();

    let find_ext = |pred: &dyn Fn(&str) -> bool| -> Option<&GithubAsset> {
        candidates.iter().copied().find(|a| {
            let lower = a.name.to_ascii_lowercase();
            arch_matches(&lower, arch) && pred(&lower)
        })
    };

    match os {
        HostOs::Windows => find_ext(&|n| n.ends_with("-setup.exe"))
            .or_else(|| find_ext(&|n| n.ends_with(".exe") && !n.contains("unins")))
            .or_else(|| find_ext(&|n| n.contains("windows") && n.ends_with(".zip"))),
        HostOs::Linux { .. } if is_appimage => find_ext(&|n| n.ends_with(".appimage")),
        HostOs::Linux { .. } => find_ext(&|n| n.ends_with(".appimage"))
            .or_else(|| find_ext(&|n| n.ends_with(".deb")))
            .or_else(|| find_ext(&|n| n.contains("linux") && n.ends_with(".tar.gz"))),
        HostOs::MacOs => {
            find_ext(&|n| n.ends_with(".app.tar.gz")).or_else(|| find_ext(&|n| n.ends_with(".dmg")))
        }
    }
}

fn parse_sha256_digest(digest: Option<&str>) -> Option<Checksum> {
    let hex = digest?.trim().strip_prefix("sha256:")?;
    let checksum = Checksum::sha256(hex);
    checksum.is_well_formed().then_some(checksum)
}

fn requester_for_update() -> anyhow::Result<RequestClient> {
    if let Ok(state) = crate::launcher::state() {
        return Ok(state.services.requester.clone());
    }
    Ok(RequestClient::new(NetConfig::default())?)
}

fn github_api_url() -> String {
    std::env::var("AMC_GITHUB_RELEASES_API")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| GITHUB_RELEASES_API_URL.to_string())
}

fn has_custom_api_override() -> bool {
    std::env::var_os("AMC_GITHUB_RELEASES_API")
        .is_some_and(|v| !v.to_string_lossy().trim().is_empty())
}

fn releases_base_url() -> &'static str {
    RELEASES_URL
        .filter(|v| !v.trim().is_empty())
        .unwrap_or("https://github.com/iHaivq/AMClauncher/releases")
        .trim_end_matches('/')
}

async fn get_text(client: &RequestClient, url: &str) -> anyhow::Result<(String, String)> {
    Ok(client.get_text(url).await?)
}

fn parse_latest_tag_from_url(final_url: &str) -> Option<String> {
    let (_, after) = final_url.split_once("/releases/tag/")?;
    let tag = after.split(['?', '#', '/']).next()?.trim();
    (!tag.is_empty()).then(|| tag.to_string())
}

fn parse_atom_releases(xml: &str, releases_base: &str) -> Vec<GithubRelease> {
    let mut out = Vec::new();
    for entry in xml.split("<entry>").skip(1) {
        let Some((body, _)) = entry.split_once("</entry>") else {
            continue;
        };
        let tag_name = body
            .split("/releases/tag/")
            .nth(1)
            .and_then(|s| s.split(['"', '\'', '<', '?', '#']).next())
            .map(str::trim)
            .unwrap_or_default()
            .to_string();
        let name = body
            .split("<title>")
            .nth(1)
            .and_then(|s| s.split_once("</title>").map(|(t, _)| t))
            .map(|t| {
                t.replace("&amp;", "&")
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .trim()
                    .to_string()
            })
            .unwrap_or_default();
        if tag_name.is_empty() && name.is_empty() {
            continue;
        }
        let html_url = if tag_name.is_empty() {
            releases_base.to_string()
        } else {
            format!("{releases_base}/tag/{tag_name}")
        };
        out.push(GithubRelease {
            tag_name,
            name,
            html_url,
            draft: false,
            assets: Vec::new(),
        });
    }
    out
}

fn parse_expanded_assets(html: &str) -> Vec<GithubAsset> {
    let mut assets = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for part in html.split("href=\"").skip(1) {
        let Some((href, _)) = part.split_once('"') else {
            continue;
        };
        if !href.contains("/releases/download/") {
            continue;
        }
        let full_url = if href.starts_with("https://") {
            href.to_string()
        } else if href.starts_with('/') {
            format!("https://github.com{href}")
        } else {
            continue;
        };
        if !is_allowed_github_url(&full_url) || !seen.insert(full_url.clone()) {
            continue;
        }
        let name = full_url
            .rsplit('/')
            .next()
            .and_then(|s| s.split(['?', '#']).next())
            .unwrap_or_default()
            .replace("%20", " ")
            .replace('+', " ");
        if name.is_empty() {
            continue;
        }
        assets.push(GithubAsset {
            name,
            browser_download_url: full_url,
            size: 0,
            digest: None,
        });
    }
    assets
}

async fn fetch_github_releases_web(
    client: &RequestClient,
    releases_base: &str,
    current: &ReleaseVersion,
) -> anyhow::Result<Vec<GithubRelease>> {
    let mut candidates = Vec::new();

    if let Ok((final_url, _)) = get_text(client, &format!("{releases_base}/latest")).await
        && let Some(tag) = parse_latest_tag_from_url(&final_url)
    {
        candidates.push(GithubRelease {
            tag_name: tag,
            name: String::new(),
            html_url: final_url,
            draft: false,
            assets: Vec::new(),
        });
    }

    if let Ok((_, atom)) = get_text(client, &format!("{releases_base}.atom")).await {
        for rel in parse_atom_releases(&atom, releases_base) {
            if !candidates.iter().any(|c| c.tag_name == rel.tag_name) {
                candidates.push(rel);
            }
        }
    }

    if candidates.is_empty() {
        anyhow::bail!("could not load GitHub releases via API or web fallback");
    }

    // Populate downloadable assets for the highest candidate version so self-update works even when REST API is rate-limited.
    let best_idx = candidates
        .iter()
        .enumerate()
        .filter_map(|(i, rel)| {
            let parsed = parse_release_version(&rel.tag_name)
                .or_else(|| parse_release_version(&rel.name))?;
            (parsed > *current).then_some((i, parsed))
        })
        .max_by(|(_, a), (_, b)| a.cmp(b))
        .map(|(i, _)| i);

    if let Some(i) = best_idx
        && !candidates[i].tag_name.is_empty()
        && let Ok(mut expanded_url) = url::Url::parse(&format!("{releases_base}/expanded_assets"))
    {
        if let Ok(mut segs) = expanded_url.path_segments_mut() {
            segs.push(&candidates[i].tag_name);
        }
        if let Ok((_, html)) = get_text(client, expanded_url.as_str()).await {
            candidates[i].assets = parse_expanded_assets(&html);
        }
    }

    Ok(candidates)
}

async fn check_github_updates(
    auto_install: bool,
    _manual: bool,
    events: EventBus,
) -> anyhow::Result<UpdateCheckOutcome> {
    let client = requester_for_update()?;
    let api_url = github_api_url();
    let current = current_release_version();
    tracing::info!(url = %api_url, current = RELEASE_VERSION, "checking GitHub releases for updates");

    let api_result: Result<Vec<GithubRelease>, _> = client
        .get_json(
            &api_url,
            &[
                ("Accept", "application/vnd.github+json"),
                ("X-GitHub-Api-Version", "2022-11-28"),
            ],
        )
        .await;

    let releases = match api_result {
        Ok(list)
            if select_github_release(&list, &current).is_some() || has_custom_api_override() =>
        {
            list
        }
        Ok(list) => {
            let base = releases_base_url();
            match fetch_github_releases_web(&client, base, &current).await {
                Ok(web_list) if select_github_release(&web_list, &current).is_some() => web_list,
                _ => list,
            }
        }
        Err(api_err) => {
            if has_custom_api_override() {
                return Err(api_err.into());
            }
            let base = releases_base_url();
            tracing::warn!(error = %api_err, "GitHub REST API unavailable; trying GitHub web fallback");
            fetch_github_releases_web(&client, base, &current)
                .await
                .map_err(|_| anyhow::anyhow!(api_err))?
        }
    };

    let Some((release, _parsed)) = select_github_release(&releases, &current) else {
        set_available_update(None);
        tracing::info!(current = RELEASE_VERSION, "no newer GitHub release available");
        return Ok(UpdateCheckOutcome::UpToDate(RELEASE_VERSION.to_string()));
    };

    let version = if release.tag_name.trim().is_empty() {
        release.name.clone()
    } else {
        release.tag_name.clone()
    };
    let page_url = if is_allowed_github_url(&release.html_url) {
        release.html_url.clone()
    } else {
        releases_base_url().to_string()
    };

    set_available_update(Some(AvailableUpdate {
        version: version.clone(),
        url: page_url.clone(),
    }));
    tracing::info!(latest = %version, current = RELEASE_VERSION, "GitHub update available");

    let target = HostTarget::native();
    let is_appimage = std::env::var_os("APPIMAGE").is_some();
    let asset = select_release_asset(release, target.os, target.arch, is_appimage);

    let self_install_asset = (!cfg!(debug_assertions))
        .then_some(asset)
        .flatten()
        .filter(|a| can_self_install_asset(target.os, &a.name, is_appimage));

    let can_self_install = self_install_asset.is_some();
    if auto_install && let Some(asset) = self_install_asset {
        if let Err(err) = download_and_install_github_asset(&client, &events, &version, asset).await {
            tracing::warn!(%version, error = %err, "GitHub self-update failed; falling back to release notification");
            notify_manual_update(&events, &version, Some(&page_url));
            return Err(err);
        }
        return Ok(UpdateCheckOutcome::Downloaded { version });
    }

    if events.ask(update_prompt(&version, can_self_install)).await?.is_none() {
        notify_manual_update(&events, &version, Some(&page_url));
        return Ok(UpdateCheckOutcome::Available {
            version,
            url: page_url,
        });
    }

    let Some(asset) = self_install_asset else {
        let download_target = asset
            .map(|a| a.browser_download_url.as_str())
            .unwrap_or(&page_url);
        crate::platform::open_url(download_target);
        return Ok(UpdateCheckOutcome::Available {
            version,
            url: page_url,
        });
    };

    if let Err(err) = download_and_install_github_asset(&client, &events, &version, asset).await {
        tracing::warn!(%version, error = %err, "GitHub self-update failed; falling back to release notification");
        notify_manual_update(&events, &version, Some(&page_url));
        return Err(err);
    }

    Ok(UpdateCheckOutcome::Downloaded { version })
}

fn can_self_install_asset(os: HostOs, asset_name: &str, is_appimage: bool) -> bool {
    let lower = asset_name.to_ascii_lowercase();
    match os {
        HostOs::Windows => lower.ends_with(".exe"),
        HostOs::Linux { .. } => is_appimage && lower.ends_with(".appimage"),
        HostOs::MacOs => false,
    }
}

async fn download_and_install_github_asset(
    client: &RequestClient,
    events: &EventBus,
    version: &str,
    asset: &GithubAsset,
) -> anyhow::Result<()> {
    let label = tf("oneclient.updater.downloading", &[&version]);
    let temp = std::env::temp_dir();
    let ext = if asset.name.to_ascii_lowercase().ends_with(".appimage") {
        "AppImage"
    } else {
        "exe"
    };
    let staged = temp.join(format!("amc-update-{}.{ext}", Uuid::new_v4()));
    let checksum = parse_sha256_digest(asset.digest.as_deref());

    let notify = ResponseNotifyOptions::standalone(label).done_label(tf(
        "oneclient.updater.finished.body",
        &[&version],
    ));

    if let Err(err) = download_verified(
        client,
        events,
        &asset.browser_download_url,
        &staged,
        checksum.as_ref(),
        asset.size,
        Some(notify),
    )
    .await
    {
        let _ = polyio::remove_file(&staged).await;
        return Err(err.into());
    }

    install_github_staged_file(&staged, asset, version)
}

#[cfg(windows)]
fn install_github_staged_file(
    staged: &Path,
    asset: &GithubAsset,
    _version: &str,
) -> anyhow::Result<()> {
    let header = std::fs::read(staged)?;
    if !header.starts_with(b"MZ") {
        let _ = std::fs::remove_file(staged);
        anyhow::bail!("downloaded file is not a valid Windows executable");
    }

    if asset.name.to_ascii_lowercase().ends_with("-setup.exe") {
        remove_leftover_installers(&std::env::temp_dir());
        shell_execute(staged, "/S")?;
        crate::ipc::send(crate::ipc::IpcCommand::Quit);
        return Ok(());
    }

    let current = std::env::current_exe()?;
    let backup = backup_exe_path(&current);
    let _ = std::fs::remove_file(&backup);

    if let Err(rename_err) = std::fs::rename(&current, &backup) {
        tracing::warn!(error = %rename_err, "cannot replace current executable in place; launching downloaded binary directly");
        shell_execute(staged, "")?;
        crate::ipc::send(crate::ipc::IpcCommand::Quit);
        return Ok(());
    }

    if let Err(move_err) = std::fs::rename(staged, &current).or_else(|_| {
        std::fs::copy(staged, &current)?;
        let _ = std::fs::remove_file(staged);
        Ok::<(), std::io::Error>(())
    }) {
        let _ = std::fs::rename(&backup, &current);
        return Err(move_err.into());
    }

    std::process::Command::new(&current).spawn()?;
    crate::ipc::send(crate::ipc::IpcCommand::Quit);
    Ok(())
}

#[cfg(target_os = "linux")]
fn install_github_staged_file(
    staged: &Path,
    _asset: &GithubAsset,
    _version: &str,
) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let bytes = std::fs::read(staged)?;
    if !bytes.starts_with(b"\x7fELF") {
        let _ = std::fs::remove_file(staged);
        anyhow::bail!("downloaded file is not a valid ELF AppImage");
    }
    let Some(appimage) = std::env::var_os("APPIMAGE").map(PathBuf::from) else {
        anyhow::bail!("not running inside an AppImage");
    };

    std::fs::set_permissions(staged, std::fs::Permissions::from_mode(0o755))?;
    if std::fs::rename(staged, &appimage).is_err() {
        let tmp_next = appimage.with_extension("AppImage.next");
        std::fs::copy(staged, &tmp_next)?;
        std::fs::set_permissions(&tmp_next, std::fs::Permissions::from_mode(0o755))?;
        std::fs::rename(&tmp_next, &appimage)?;
        let _ = std::fs::remove_file(staged);
    }

    std::process::Command::new(&appimage).spawn()?;
    crate::ipc::send(crate::ipc::IpcCommand::Quit);
    Ok(())
}

#[cfg(all(not(windows), not(target_os = "linux")))]
fn install_github_staged_file(
    _staged: &Path,
    _asset: &GithubAsset,
    _version: &str,
) -> anyhow::Result<()> {
    anyhow::bail!("direct self-replacement is not supported on this platform")
}

async fn download_and_install_packager(update: Update, events: EventBus) -> anyhow::Result<()> {
    let progress_id = Uuid::new_v4();
    let version = update.version.clone();
    let label = tf("oneclient.updater.downloading", &[&version]);

    events.progress(progress_id, &label, 0, 0);

    tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        let downloaded = Cell::new(0u64);
        let last_sent = Cell::new(0u64);

        let bytes = update.download_extended(
            |chunk, total| {
                let now = downloaded.get() + chunk as u64;
                downloaded.set(now);
                let total = total.unwrap_or(0);

                if now == chunk as u64
                    || (total > 0 && now >= total)
                    || now - last_sent.get() >= PROGRESS_STEP
                {
                    last_sent.set(now);
                    events.progress(progress_id, &label, now, total);
                }
            },
            || {},
        )?;

        let total = downloaded.get().max(1);
        events.progress(progress_id, &label, total, total);

        if let Err(err) = install(&update, bytes) {
            let releases = RELEASES_URL.unwrap_or("https://github.com/iHaivq/AMClauncher/releases");
            events.fail_progress(
                progress_id,
                t("oneclient.updater.failed.title"),
                tf("oneclient.updater.manual.body", &[&version, &releases]),
            );
            return Err(err);
        }

        // Converts the same download card into its finished state rather than adding a second
        events.finish_progress(
            progress_id,
            t("oneclient.updater.finished.title"),
            tf("oneclient.updater.finished.body", &[&version]),
        );
        Ok(())
    })
    .await??;

    tracing::info!("update installed; restart to apply");
    Ok(())
}

#[cfg(windows)]
fn install(update: &Update, bytes: Vec<u8>) -> anyhow::Result<()> {
    use cargo_packager_updater::UpdateFormat;

    if !matches!(update.format, UpdateFormat::Nsis) {
        return Ok(update.install(bytes)?);
    }

    let temp = std::env::temp_dir();
    remove_leftover_installers(&temp);

    let installer = temp.join(format!("{INSTALLER_PREFIX}{}.exe", Uuid::new_v4()));
    let started = std::fs::write(&installer, &bytes)
        .map_err(anyhow::Error::from)
        .and_then(|()| shell_execute(&installer, &command_line(&installer_args(update))));
    if let Err(err) = started {
        let _ = std::fs::remove_file(&installer);
        return Err(err.context("installer failed to start"));
    }

    crate::ipc::send(crate::ipc::IpcCommand::Quit);
    Ok(())
}

#[cfg(windows)]
const INSTALLER_PREFIX: &str = "oneclient-update-";

#[cfg(windows)]
fn remove_leftover_installers(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(INSTALLER_PREFIX) && name.ends_with(".exe") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(windows)]
fn installer_args(update: &Update) -> Vec<String> {
    let win_config = update.config.windows.clone().unwrap_or_default();
    win_config
        .install_mode
        .unwrap_or_default()
        .nsis_args()
        .iter()
        .map(|arg| (*arg).to_string())
        .chain(win_config.installer_args.unwrap_or_default())
        .collect()
}

#[cfg(windows)]
fn command_line(args: &[String]) -> String {
    let quote = |arg: &String| {
        if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
            return arg.clone();
        }
        let mut quoted = String::from('"');
        let mut slashes = 0;
        for c in arg.chars() {
            if c == '\\' {
                slashes += 1;
                continue;
            }
            let escapes = if c == '"' { slashes * 2 + 1 } else { slashes };
            quoted.extend(std::iter::repeat_n('\\', escapes));
            quoted.push(c);
            slashes = 0;
        }
        quoted.extend(std::iter::repeat_n('\\', slashes * 2));
        quoted.push('"');
        quoted
    };
    args.iter().map(quote).collect::<Vec<_>>().join(" ")
}

#[cfg(windows)]
fn shell_execute(file: &Path, parameters: &str) -> anyhow::Result<()> {
    use windows::Win32::UI::Shell::{
        SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR, w};

    let file = HSTRING::from(file);
    let parameters = HSTRING::from(parameters);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("open"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }?;
    Ok(())
}

#[cfg(not(windows))]
fn install(update: &Update, bytes: Vec<u8>) -> anyhow::Result<()> {
    Ok(update.install(bytes)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_emulated_windows_x64_build_moves_to_arm64() {
        let target = |os, arch, native| native_update_target(HostTarget { arch, os }, native);
        let (x64, arm64) = (HostArch::X86_64, HostArch::Aarch64);

        assert_eq!(target(HostOs::Windows, x64, arm64), Some("windows-aarch64"));
        assert_eq!(target(HostOs::Windows, x64, x64), None);
        assert_eq!(target(HostOs::Windows, arm64, arm64), None);
        assert_eq!(target(HostOs::MacOs, x64, arm64), None);
    }

    #[test]
    fn release_version_parses_beta_and_semver_tags_and_orders_correctly() {
        let beta07 = parse_release_version("beta-0.7").unwrap();
        let pkg07 = parse_release_version("0.7.0-beta").unwrap();
        let beta06 = parse_release_version("beta-0.6").unwrap();
        let beta071 = parse_release_version("beta-0.7.1").unwrap();
        let beta08 = parse_release_version("beta-0.8").unwrap();
        let beta08_compact = parse_release_version("beta0.8").unwrap();
        let beta08_spaced = parse_release_version("beta 0.8").unwrap();
        let beta08_titled = parse_release_version("AMC Launcher beta 0.8").unwrap();
        let pkg08 = parse_release_version("0.8.0-beta").unwrap();
        let stable07 = parse_release_version("v0.7.0").unwrap();
        let stable08 = parse_release_version("0.8.0").unwrap();
        let rel10 = parse_release_version("1.0").unwrap();
        let rel10_bracket = parse_release_version("AMC Launcher 1.0 [release]").unwrap();
        let patch1_spaced = parse_release_version("1.0 patch 1").unwrap();
        let patch1_titled = parse_release_version("AMC Launcher 1.0 patch 1").unwrap();
        let patch1_dashed = parse_release_version("1.0-patch-1").unwrap();
        let semver101 = parse_release_version("1.0.1").unwrap();
        let patch2_spaced = parse_release_version("1.0 patch 2").unwrap();
        let patch2_titled = parse_release_version("AMC Launcher 1.0 patch 2").unwrap();
        let semver102 = parse_release_version("1.0.2").unwrap();
        let patch3_spaced = parse_release_version("1.0 patch 3").unwrap();
        let patch3_titled = parse_release_version("AMC Launcher 1.0 patch 3").unwrap();
        let semver103 = parse_release_version("1.0.3").unwrap();

        assert_eq!(beta07, pkg07);
        assert_eq!(beta08, beta08_compact);
        assert_eq!(beta08_compact, beta08_spaced);
        assert_eq!(beta08_spaced, beta08_titled);
        assert_eq!(beta08_titled, pkg08);
        assert_eq!(rel10, rel10_bracket);
        assert_eq!(patch1_spaced, semver101);
        assert_eq!(patch1_titled, semver101);
        assert_eq!(patch1_dashed, semver101);
        assert_eq!(patch2_spaced, semver102);
        assert_eq!(patch2_titled, semver102);
        assert_eq!(patch3_spaced, semver103);
        assert_eq!(patch3_titled, semver103);
        assert!(beta06 < beta07);
        assert!(beta071 > beta07);
        assert!(beta08 > beta071);
        assert!(beta08_compact > beta07);
        assert!(rel10 > beta08);
        assert!(rel10 > stable08);
        assert!(patch1_spaced > rel10);
        assert!(patch2_spaced > patch1_spaced);
        assert!(patch3_spaced > patch2_spaced);
        assert!(semver101 > rel10);
        assert!(stable07 > beta07);
        assert!(stable08 > stable07);
        assert!(parse_release_version("not-a-version").is_none());
    }

    #[test]
    fn github_web_fallback_parses_latest_atom_and_assets() {
        assert_eq!(
            parse_latest_tag_from_url("https://github.com/iHaivq/AMClauncher/releases/tag/1.0"),
            Some("1.0".to_string())
        );
        let atom = r#"
<feed><entry>
  <link href="https://github.com/iHaivq/AMClauncher/releases/tag/1.0"/>
  <title>AMC Launcher 1.0</title>
</entry></feed>"#;
        let parsed = parse_atom_releases(atom, "https://github.com/iHaivq/AMClauncher/releases");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].tag_name, "1.0");
        assert_eq!(parsed[0].name, "AMC Launcher 1.0");

        let html = r#"
<a href="/iHaivq/AMClauncher/releases/download/1.0/AMC-Launcher-1.0-windows-x86_64.zip">zip</a>
<a href="/iHaivq/AMClauncher/releases/download/1.0/AMC.Launcher.exe">exe</a>"#;
        let assets = parse_expanded_assets(html);
        assert_eq!(assets.len(), 2);
        assert_eq!(assets[1].name, "AMC.Launcher.exe");
    }

    #[test]
    fn github_release_selector_picks_newest_non_draft_higher_than_current() {
        let current = parse_release_version("beta-0.7").unwrap();
        let releases = vec![
            GithubRelease {
                tag_name: "beta-0.9".into(),
                name: String::new(),
                html_url: "https://github.com/iHaivq/AMClauncher/releases/tag/beta-0.9".into(),
                draft: true,
                assets: vec![],
            },
            GithubRelease {
                tag_name: "beta-0.7".into(),
                name: String::new(),
                html_url: "https://github.com/iHaivq/AMClauncher/releases/tag/beta-0.7".into(),
                draft: false,
                assets: vec![],
            },
            GithubRelease {
                tag_name: "beta-0.8".into(),
                name: String::new(),
                html_url: "https://github.com/iHaivq/AMClauncher/releases/tag/beta-0.8".into(),
                draft: false,
                assets: vec![],
            },
        ];

        let (selected, _) = select_github_release(&releases, &current).unwrap();
        assert_eq!(selected.tag_name, "beta-0.8");
    }

    #[test]
    fn github_asset_selector_prefers_matching_os_and_arch() {
        let release = GithubRelease {
            tag_name: "beta-0.8".into(),
            name: String::new(),
            html_url: "https://github.com/iHaivq/AMClauncher/releases/tag/beta-0.8".into(),
            draft: false,
            assets: vec![
                GithubAsset {
                    name: "AMC-Launcher-beta-0.8-linux-x86_64.deb".into(),
                    browser_download_url: "https://github.com/iHaivq/AMClauncher/releases/download/beta-0.8/a.deb".into(),
                    size: 100,
                    digest: None,
                },
                GithubAsset {
                    name: "AMC-Launcher-beta-0.8-linux-x86_64.AppImage".into(),
                    browser_download_url: "https://github.com/iHaivq/AMClauncher/releases/download/beta-0.8/a.AppImage".into(),
                    size: 200,
                    digest: None,
                },
                GithubAsset {
                    name: "AMC.Launcher.exe".into(),
                    browser_download_url: "https://github.com/iHaivq/AMClauncher/releases/download/beta-0.8/AMC.Launcher.exe".into(),
                    size: 300,
                    digest: Some("sha256:260bada686fc60200f82eceb3d3e8dedb7afb12082fdaf3dfc837ca3782ddcde".into()),
                },
            ],
        };

        assert_eq!(
            select_release_asset(&release, HostOs::Windows, HostArch::X86_64, false)
                .unwrap()
                .name,
            "AMC.Launcher.exe"
        );
        assert_eq!(
            select_release_asset(&release, HostOs::Linux { musl: false }, HostArch::X86_64, true)
                .unwrap()
                .name,
            "AMC-Launcher-beta-0.8-linux-x86_64.AppImage"
        );
        assert!(parse_sha256_digest(release.assets[2].digest.as_deref()).is_some());
        assert!(parse_sha256_digest(Some("sha256:bad")).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn installer_arguments_survive_windows_command_line_parsing() {
        let args: Vec<String> = ["/P", "", "a b", r#"say "hi""#, r"C:\my dir\", r#"x\"y"#]
            .map(String::from)
            .to_vec();
        assert_eq!(
            command_line(&args),
            r#"/P "" "a b" "say \"hi\"" "C:\my dir\\" "x\\\"y""#
        );
    }

    #[cfg(windows)]
    #[test]
    fn leftover_installers_are_removed_and_other_files_kept() {
        let dir = std::env::temp_dir().join(format!("oneclient-updater-test-{}", Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let leftover = dir.join(format!("{INSTALLER_PREFIX}old.exe"));
        let unrelated = dir.join("other.exe");
        std::fs::write(&leftover, b"").unwrap();
        std::fs::write(&unrelated, b"").unwrap();

        remove_leftover_installers(&dir);

        assert!(!leftover.exists());
        assert!(unrelated.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
