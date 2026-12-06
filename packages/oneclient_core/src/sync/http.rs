use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use oneclient_auth::AuthService;

use super::store::{SyncAccount, SyncError, SyncRecord, SyncStore, SyncUpload};
use crate::sharing::ShareCode;

/// Remote Poly+ cloud sync is disabled in AMC Launcher.
#[derive(Clone)]
pub struct HttpSyncStore {
    _auth: Arc<AuthService>,
}

impl HttpSyncStore {
    #[must_use]
    pub fn new(auth: Arc<AuthService>) -> Self {
        Self { _auth: auth }
    }

    fn disabled<T>() -> Result<T, SyncError> {
        Err(SyncError::Unavailable(
            "Cloud sync is disabled in AMC Launcher.".into(),
        ))
    }
}

#[async_trait]
impl SyncStore for HttpSyncStore {
    fn name(&self) -> &'static str {
        "disabled"
    }

    async fn list(&self, _account: &SyncAccount) -> Result<Vec<SyncRecord>, SyncError> {
        Self::disabled()
    }

    async fn get(&self, _account: &SyncAccount, _id: &ShareCode) -> Result<SyncRecord, SyncError> {
        Self::disabled()
    }

    async fn create(
        &self,
        _account: &SyncAccount,
        _payload: &Path,
        _upload: SyncUpload<'_>,
    ) -> Result<SyncRecord, SyncError> {
        Self::disabled()
    }

    async fn put(
        &self,
        _account: &SyncAccount,
        _id: &ShareCode,
        _if_match: u64,
        _payload: &Path,
        _upload: SyncUpload<'_>,
    ) -> Result<SyncRecord, SyncError> {
        Self::disabled()
    }

    async fn download(
        &self,
        _account: &SyncAccount,
        _id: &ShareCode,
        _dest: &Path,
    ) -> Result<SyncRecord, SyncError> {
        Self::disabled()
    }

    async fn delete(
        &self,
        _account: &SyncAccount,
        _id: &ShareCode,
        _if_match: Option<u64>,
    ) -> Result<(), SyncError> {
        Self::disabled()
    }
}
