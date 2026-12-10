pub const DUMMY_REPLACE_NEWLINE: &str = "\n";

pub const MICROSOFT_CLIENT_ID: &str = match option_env!("AMC_MICROSOFT_CLIENT_ID") {
    Some(id) => id,
    None => "9419b7ee-1448-4d1b-b52a-550d8f36ab56",
};
pub const MINECRAFT_SCOPES: &str = "XboxLive.SignIn XboxLive.offline_access";
pub const CURSEFORGE_API_KEY: &str = match option_env!("AMC_CURSEFORGE_API_KEY") {
    Some(key) => key,
    None => "$2a$10$6utA1UNSmFPrE/Lh7b7ndeeGmiOkjKNY8kpFB0fsmE/d42ZAfFgCe",
};
pub const DISCORD_CLIENT_ID: &str = match option_env!("AMC_DISCORD_CLIENT_ID") {
    Some(id) => id,
    None => "1560334756380409987",
};

#[must_use]
pub fn resolve_microsoft_client_id() -> Option<String> {
    resolve_env_or_default("AMC_MICROSOFT_CLIENT_ID", MICROSOFT_CLIENT_ID)
}

#[must_use]
pub fn resolve_discord_client_id() -> Option<String> {
    resolve_env_or_default("AMC_DISCORD_CLIENT_ID", DISCORD_CLIENT_ID)
}

fn resolve_env_or_default(env_key: &str, default: &str) -> Option<String> {
    std::env::var(env_key)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let trimmed = default.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        })
}

pub const MODRINTH_API_URL: &str = "https://api.modrinth.com";
pub const MODRINTH_CDN_PREFIX: &str = "https://cdn.modrinth.com/data/";
pub const CURSEFORGE_API_URL: &str = "https://api.curseforge.com/v1";
pub const CURSEFORGE_GAME_ID: u32 = 432;
pub const METADATA_API_URL: &str = "https://meta.polyfrost.org";
pub const MCLOGS_API_URL: &str = "https://api.mclo.gs/1";
pub const SKYCLIENT_BASE_URL: &str =
    "https://raw.githubusercontent.com/SkyblockClient/SkyblockClient-REPO/refs/heads/main/v1";
pub const META_URL_BASE: &str = "https://data-v2.polyfrost.org";
pub const TOS_URL: &str = "https://polyfrost.org/legal/terms";
pub const PRIVACY_URL: &str = "https://polyfrost.org/legal/privacy";
pub const CRASH_DATA_URL: &str =
    "https://raw.githubusercontent.com/Polyfrost/CrashData/refs/heads/main/crashes.json";

pub const GITHUB_REPO_URL: &str = "https://github.com/iHaivq/AMClauncher";
pub const DISCORD_RPC_ICON_URL: &str =
    "https://raw.githubusercontent.com/iHaivq/AMClauncher/main/packages/oneclient_app/icons/512x512.png";
pub const DISCORD_URL: &str = "https://discord.gg/xBegeUGEx2";

pub const RELEASE_VERSION: &str = "1.0 patch 3";

pub const SENTRY_DSN: Option<&str> = option_env!("AMC_SENTRY_DSN");

pub const LAUNCHER_LABEL: &str = concat!(
    "AMC Launcher 1.0 patch 3",
    cfg_select! {
        debug_assertions => " (debug)",
        _ => " (release)"
    }
);

pub const TARGET_OS: &str = cfg_select! {
    target_os = "windows" => "windows",
    target_os = "macos" => "osx",
    target_os = "linux" => "linux"
};

pub const NATIVE_ARCH: &str = cfg_select! {
    target_arch = "x86" => "32",
    target_arch = "x86_64" => "64",
    _ => "64"
};

pub const JAVA_BIN: &str = if cfg!(windows) { "javaw.exe" } else { "java" };

pub const ARCH_WIDTH: &str = if cfg!(target_pointer_width = "64") {
    "64"
} else {
    "32"
};

pub const LINE_ENDING: &str = if cfg!(windows) { "\r\n" } else { "\n" };
pub const CLASSPATH_SEPARATOR: &str = if cfg!(windows) { ";" } else { ":" };

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_amc_branding_constants_match_patch3() {
        assert_eq!(DISCORD_CLIENT_ID, "1560334756380409987");
        assert_eq!(RELEASE_VERSION, "1.0 patch 3");
    }
}
