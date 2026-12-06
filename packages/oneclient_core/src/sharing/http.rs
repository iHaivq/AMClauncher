use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use oneclient_auth::AuthService;

use super::code::ShareCode;
use super::store::{
    Collaborator, PublishedShare, RemoteShare, ShareMeta, ShareStore, SharingError,
};

/// Remote Poly+ instance sharing is disabled in AMC Launcher.
/// Local .mrpack / .zip instance export remains active in `clusters::export`.
#[derive(Clone)]
pub struct HttpShareStore {
    _auth: Arc<AuthService>,
}

impl HttpShareStore {
    #[must_use]
    pub fn new(auth: Arc<AuthService>) -> Self {
        Self { _auth: auth }
    }

    fn disabled<T>() -> Result<T, SharingError> {
        Err(SharingError::Unavailable(
            "Online instance share codes are disabled in AMC Launcher; export to a local file instead.".into(),
        ))
    }
}

#[async_trait]
impl ShareStore for HttpShareStore {
    fn name(&self) -> &'static str {
        "disabled"
    }

    async fn publish(
        &self,
        _payload: &Path,
        _meta: &ShareMeta,
    ) -> Result<PublishedShare, SharingError> {
        Self::disabled()
    }

    async fn update(
        &self,
        _share: &PublishedShare,
        _payload: &Path,
        _meta: &ShareMeta,
    ) -> Result<PublishedShare, SharingError> {
        Self::disabled()
    }

    async fn describe(&self, _code: &ShareCode) -> Result<RemoteShare, SharingError> {
        Self::disabled()
    }

    async fn fetch(&self, _code: &ShareCode, _dest: &Path) -> Result<RemoteShare, SharingError> {
        Self::disabled()
    }

    async fn update_from(
        &self,
        _share: &PublishedShare,
        _base_revision: u64,
        _payload: &Path,
        _meta: &ShareMeta,
    ) -> Result<PublishedShare, SharingError> {
        Self::disabled()
    }

    async fn collaborators(&self, _share: &ShareCode) -> Result<Vec<Collaborator>, SharingError> {
        Self::disabled()
    }

    async fn add_collaborator(
        &self,
        _share: &ShareCode,
        _username: &str,
    ) -> Result<Collaborator, SharingError> {
        Self::disabled()
    }

    async fn remove_collaborator(
        &self,
        _share: &ShareCode,
        _uuid: uuid::Uuid,
    ) -> Result<(), SharingError> {
        Self::disabled()
    }

    async fn revoke(&self, _share: &PublishedShare) -> Result<(), SharingError> {
        Self::disabled()
    }
}
