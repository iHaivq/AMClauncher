use oneclient_content::packages::ProviderId;

#[derive(Debug, Clone, Copy)]
pub struct EssentialPackage {
    pub provider: ProviderId,
    pub project_id: &'static str,
    pub name: &'static str,
    pub disable_body: fn() -> &'static str,
    pub remove_body: fn() -> &'static str,
}

impl PartialEq for EssentialPackage {
    fn eq(&self, other: &Self) -> bool {
        self.provider == other.provider && self.project_id == other.project_id
    }
}

impl Eq for EssentialPackage {}

// Client/Poly+ packages are removed from AMC Launcher.
pub const ESSENTIAL_PACKAGES: &[EssentialPackage] = &[];

pub fn lookup(provider: ProviderId, package_id: &str) -> Option<&'static EssentialPackage> {
    ESSENTIAL_PACKAGES
        .iter()
        .find(|package| package.provider == provider && package.project_id == package_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_polyplus_packages_are_guarded() {
        assert!(lookup(ProviderId::Modrinth, "Iw9mZi4a").is_none());
        assert!(lookup(ProviderId::Modrinth, "AibBIVmj").is_none());
    }
}
