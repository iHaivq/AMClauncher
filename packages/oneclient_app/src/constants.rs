pub const WINDOW_APP_ID: &str = "amc_launcher";
pub const WINDOW_TITLE: &str = "AMC Launcher";

// Update distribution credentials/endpoints are intentionally left unconfigured
// until public release; set AMC_UPDATER_PUBKEY / AMC_UPDATER_ENDPOINT at build time.
pub const UPDATER_PUBKEY: Option<&str> = option_env!("AMC_UPDATER_PUBKEY");
pub const UPDATER_ENDPOINT: Option<&str> = option_env!("AMC_UPDATER_ENDPOINT");
pub const RELEASES_URL: Option<&str> = option_env!("AMC_RELEASES_URL");
