use bytes::Bytes;
use freya::prelude::*;

use crate::AppAssets;

/// Resolves active `(skin_bytes, is_slim, cape_bytes)` for an account, preferring
/// client-side overrides before falling back to the cached Mojang profile.
pub fn use_player_cosmetics(uuid: String) -> (Bytes, bool, Option<Bytes>) {
    let local_query = super::use_local_account_cosmetics(uuid.clone());
    let local = crate::hooks::settled_or_loading(&local_query).unwrap_or_default();

    let profile = super::use_player_profile(uuid.clone(), None::<String>);
    let (skin_url, is_slim, cape_url) = crate::hooks::settled_or_loading(&profile)
        .map_or((None, false, None), |profile| {
            (profile.skin_url, profile.is_slim, profile.cape_url)
        });

    let skin_query = super::use_cached_image(skin_url.clone(), 256);
    let cape_query = super::use_cached_image(cape_url.clone(), 256);

    let steve = use_memo(|| AppAssets::get_bytes("steve.png").unwrap_or_default());
    let alex = use_memo(|| AppAssets::get_bytes("alex.png").unwrap_or_default());

    let default_slim = (java_string_hash(&uuid) & 1) == 1;

    let (skin, slim) = match local.skin {
        Some((bytes, slim)) => (Bytes::from(bytes), slim),
        None => match crate::hooks::loaded_image(skin_url.as_deref(), &skin_query) {
            Some((_, bytes)) => (bytes, is_slim),
            None if default_slim => (alex.read().clone(), true),
            None => (steve.read().clone(), false),
        },
    };

    let cape = match local.cape {
        Some(bytes) => Some(Bytes::from(bytes)),
        None => crate::hooks::loaded_image(cape_url.as_deref(), &cape_query)
            .map(|(_, bytes)| bytes),
    };

    (skin, slim, cape)
}

pub fn use_player_skin(uuid: String) -> (Bytes, bool) {
    let (skin, slim, _) = use_player_cosmetics(uuid);
    (skin, slim)
}

fn java_string_hash(s: &str) -> i32 {
    let mut h: i32 = 0;
    for c in s.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(c as i32);
    }
    h
}
