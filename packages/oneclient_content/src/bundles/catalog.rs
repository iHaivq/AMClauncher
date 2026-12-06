use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;

use async_zip::Compression;
use async_zip::ZipEntryBuilder;
use async_zip::tokio::write::ZipFileWriter;
use serde::Deserialize;

use crate::bundles::manifest::{BundleManifest as RemoteBundleManifest, RemoteBundleEntry};
use crate::error::{ContentError, ContentResult};

const EMBEDDED_BUNDLES_JSON: &str = include_str!("../../assets/amc_bundles.json");

#[derive(Debug, Deserialize)]
struct EmbeddedBundleSpec {
    mc_version: String,
    loader: String,
    remote_path: String,
    file_name: String,
    manifest: serde_json::Value,
    fabric_loader_dependencies_json: Option<String>,
}

/// Ensures local optimization-only `.mrpack` archives match the embedded catalog
/// and returns the catalog manifest plus whether any archive on disk changed.
pub(crate) async fn ensure_embedded_catalog(
    bundles_root: &Path,
) -> ContentResult<(RemoteBundleManifest, bool)> {
    let specs: Vec<EmbeddedBundleSpec> = serde_json::from_str(EMBEDDED_BUNDLES_JSON)?;
    let archives_dir = bundles_root.join("bundles");
    polyio::create_dir_all(&archives_dir).await?;

    let mut versions: HashMap<String, HashMap<String, Vec<RemoteBundleEntry>>> = HashMap::new();
    let mut any_changed = false;

    for spec in specs {
        let zip_bytes = build_mrpack_bytes(&spec).await?;
        let sha1 = polyio::sha1_bytes(&zip_bytes);
        let disk_path = archives_dir.join(&spec.file_name);

        if !oneclient_net::matches_on_disk(&disk_path, &sha1).await {
            polyio::write_atomic(&disk_path, &zip_bytes).await?;
            any_changed = true;
        }

        versions
            .entry(spec.mc_version)
            .or_default()
            .entry(spec.loader)
            .or_default()
            .push(RemoteBundleEntry {
                path: spec.remote_path,
                sha1,
            });
    }

    Ok((RemoteBundleManifest { versions }, any_changed))
}

async fn build_mrpack_bytes(spec: &EmbeddedBundleSpec) -> ContentResult<Vec<u8>> {
    let manifest_bytes = serde_json::to_vec_pretty(&spec.manifest)?;
    let cursor = Cursor::new(Vec::new());
    let mut writer = ZipFileWriter::with_tokio(cursor);

    let index_entry = ZipEntryBuilder::new("modrinth.index.json".into(), Compression::Deflate);
    writer
        .write_entry_whole(index_entry, &manifest_bytes)
        .await
        .map_err(zip_err)?;

    if let Some(deps_json) = &spec.fabric_loader_dependencies_json {
        let deps_entry = ZipEntryBuilder::new(
            "overrides/config/fabric_loader_dependencies.json".into(),
            Compression::Deflate,
        );
        writer
            .write_entry_whole(deps_entry, deps_json.as_bytes())
            .await
            .map_err(zip_err)?;
    }

    let writer = writer.close().await.map_err(zip_err)?;
    Ok(writer.into_inner().into_inner())
}

fn zip_err(err: async_zip::error::ZipError) -> ContentError {
    ContentError::InvalidData {
        reason: format!("failed to build optimization bundle archive: {err}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bundles::polymrpack;

    #[tokio::test]
    async fn embedded_catalog_generates_clean_optimization_bundles() {
        let dir = polyio::testing::ScratchDir::new("amc-bundles");
        let (manifest, changed) = ensure_embedded_catalog(dir.path()).await.unwrap();
        assert!(changed);
        assert_eq!(manifest.versions.len(), 7);

        let excluded = ["AibBIVmj", "Iw9mZi4a", "eHe8QhtD", "hbSfT032", "FpA7WWnj", "UlfKEvQE"];
        for (mc_ver, loaders) in &manifest.versions {
            for (loader, entries) in loaders {
                assert_eq!(entries.len(), 1, "expected 1 optimization bundle for {mc_ver}/{loader}");
                let file_name = entries[0].path.rsplit('/').next().unwrap();
                let archive = dir.path().join("bundles").join(file_name);
                let parsed = polymrpack::read_manifest_from_archive(&archive).await.unwrap();
                assert_eq!(parsed.category, "Performance");
                for f in &parsed.files {
                    let pid = f.kind.package_id();
                    assert!(
                        !excluded.contains(&pid.as_str()),
                        "excluded Polyfrost client mod {pid} leaked into {mc_ver}"
                    );
                }
                if loader == "fabric" {
                    assert!(
                        parsed.files.iter().any(|f| f.kind.package_id() == "YL57xq9U" && f.is_optional_offer()),
                        "missing optional Iris Shaders in {mc_ver}"
                    );
                    assert!(
                        parsed.files.iter().any(|f| f.kind.package_id() == "w7ThoJFB" && f.is_optional_offer()),
                        "missing optional Zoomify in {mc_ver}"
                    );
                }
            }
        }

        let (_, changed_again) = ensure_embedded_catalog(dir.path()).await.unwrap();
        assert!(!changed_again);
    }
}
