use std::collections::BTreeSet;
use std::sync::Arc;

use oneclient_core::LauncherState;
use oneclient_core::sync::{CloudSync, SyncError};
use oneclient_db::models::ClusterId;

use super::Actions;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudSignal {
    Changed(Option<ClusterId>),
    Exited(ClusterId),
}

pub fn cloud_sync_signal(_signal: CloudSignal) {}

#[must_use]
pub fn cloud_engine() -> Option<Arc<CloudSync>> {
    None
}

pub async fn forget_deleted_cluster(_state: &LauncherState, _cluster_id: ClusterId) {}

pub async fn load_sync_left_out(_cluster_id: ClusterId) -> BTreeSet<String> {
    BTreeSet::new()
}

impl Actions {
    pub fn start_cloud_sync(&self) {}

    pub async fn refresh_cloud_sync(&self) {}

    pub fn sync_cluster_now(&self, _cluster_id: ClusterId) {
        self.notify("Cloud sync unavailable")
            .body(SyncError::Unavailable("Cloud sync is disabled in AMC Launcher.".into()).to_string())
            .error()
            .toast_only()
            .send();
    }

    pub fn sync_all_clusters(&self) {}

    pub fn forget_sync_cluster(&self, _cluster_id: ClusterId) {}

    pub fn resolve_sync_conflict(&self, _cluster_id: ClusterId, _resolution: oneclient_core::sync::Resolution) {}
}
