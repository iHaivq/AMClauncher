pub const WINDOW_APP_ID: &str = "amc_launcher";
pub const WINDOW_TITLE: &str = "AMC Launcher";

pub const GITHUB_REPO: &str = "iHaivq/AMClauncher";
pub const DEFAULT_RELEASES_URL: &str = "https://github.com/iHaivq/AMClauncher/releases";
pub const GITHUB_RELEASES_API_URL: &str =
    "https://api.github.com/repos/iHaivq/AMClauncher/releases?per_page=10";

// Optional cargo-packager signed manifest endpoint; when unset, updates check GitHub Releases.
pub const UPDATER_PUBKEY: Option<&str> = option_env!("AMC_UPDATER_PUBKEY");
pub const UPDATER_ENDPOINT: Option<&str> = option_env!("AMC_UPDATER_ENDPOINT");
pub const RELEASES_URL: Option<&str> = match option_env!("AMC_RELEASES_URL") {
    Some(url) => Some(url),
    None => Some(DEFAULT_RELEASES_URL),
};
