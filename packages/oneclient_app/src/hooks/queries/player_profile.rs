use std::time::Duration;

use freya::query::{QueriesStorage, Query, QueryCapability, UseQuery, use_query};
use oneclient_core::LauncherError;
use oneclient_core::skins::{
    AccountPreviewCosmetics, SkinsState, load_state, read_account_preview_cosmetics,
};
use oneclient_mc::{self as minecraft, PlayerProfileView};
use uuid::Uuid;

const PROFILE_STALE: Duration = Duration::from_secs(30 * 60);
const PROFILE_CLEAN: Duration = Duration::from_secs(2 * 60 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FetchPlayerProfileQuery;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PlayerProfileQueryKeys {
    pub uuid: String,
    pub access_token: Option<String>,
}

impl QueryCapability for FetchPlayerProfileQuery {
    type Ok = PlayerProfileView;
    type Err = LauncherError;
    type Keys = PlayerProfileQueryKeys;

    async fn run(&self, keys: &Self::Keys) -> Result<Self::Ok, Self::Err> {
        let access_token = keys.access_token.clone();

        let state = crate::launcher::state()?;
        let client = &state.services.requester;

        Ok(
            minecraft::fetch_player_profile_view(client, &keys.uuid, access_token.as_deref())
                .await?,
        )
    }
}

pub fn use_player_profile(
    uuid: impl Into<String>,
    access_token: Option<impl Into<String>>,
) -> UseQuery<FetchPlayerProfileQuery> {
    use_query(
        Query::new(
            PlayerProfileQueryKeys {
                uuid: uuid.into(),
                access_token: access_token.map(|s| s.into()),
            },
            FetchPlayerProfileQuery,
        )
        .stale_time(PROFILE_STALE)
        .clean_time(PROFILE_CLEAN),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AccountFullProfileQuery;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AccountFullProfileKeys {
    pub uuid: String,
    pub is_microsoft: bool,
}

impl QueryCapability for AccountFullProfileQuery {
    type Ok = PlayerProfileView;
    type Err = LauncherError;
    type Keys = AccountFullProfileKeys;

    async fn run(&self, keys: &Self::Keys) -> Result<Self::Ok, Self::Err> {
        let state = crate::launcher::state()?;
        let client = state.services.requester.clone();
        let uuid = keys.uuid.clone();
        let is_microsoft = keys.is_microsoft;

        crate::launcher::off_ui(async move {
            let token = if is_microsoft
                && let Ok(id) = Uuid::parse_str(&uuid)
            {
                state
                    .auth
                    .account_for_launch(id)
                    .await
                    .ok()
                    .map(|acc| acc.access_token)
            } else {
                None
            };

            Ok(minecraft::fetch_player_profile_view(&client, &uuid, token.as_deref()).await?)
        })
        .await
    }
}

pub fn use_account_full_profile(
    uuid: impl Into<String>,
    is_microsoft: bool,
) -> UseQuery<AccountFullProfileQuery> {
    use_query(
        Query::new(
            AccountFullProfileKeys {
                uuid: uuid.into(),
                is_microsoft,
            },
            AccountFullProfileQuery,
        )
        .stale_time(PROFILE_STALE)
        .clean_time(PROFILE_CLEAN),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AccountLocalCosmeticsQuery;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AccountLocalCosmeticsKeys {
    pub uuid: String,
}

impl QueryCapability for AccountLocalCosmeticsQuery {
    type Ok = AccountPreviewCosmetics;
    type Err = LauncherError;
    type Keys = AccountLocalCosmeticsKeys;

    async fn run(&self, keys: &Self::Keys) -> Result<Self::Ok, Self::Err> {
        let uuid = keys.uuid.clone();
        crate::launcher::off_ui(async move { read_account_preview_cosmetics(&uuid).await }).await
    }
}

pub fn use_local_account_cosmetics(
    uuid: impl Into<String>,
) -> UseQuery<AccountLocalCosmeticsQuery> {
    use_query(Query::new(
        AccountLocalCosmeticsKeys { uuid: uuid.into() },
        AccountLocalCosmeticsQuery,
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SkinsLibraryQuery;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SkinsLibraryKeys;

impl QueryCapability for SkinsLibraryQuery {
    type Ok = SkinsState;
    type Err = LauncherError;
    type Keys = SkinsLibraryKeys;

    async fn run(&self, _keys: &Self::Keys) -> Result<Self::Ok, Self::Err> {
        crate::launcher::off_ui(load_state()).await
    }
}

pub fn use_skins_library() -> UseQuery<SkinsLibraryQuery> {
    use_query(Query::new(SkinsLibraryKeys, SkinsLibraryQuery))
}

pub async fn invalidate_player_cosmetics_queries() {
    QueriesStorage::<FetchPlayerProfileQuery>::invalidate_all().await;
    QueriesStorage::<AccountFullProfileQuery>::invalidate_all().await;
    QueriesStorage::<AccountLocalCosmeticsQuery>::invalidate_all().await;
    QueriesStorage::<SkinsLibraryQuery>::invalidate_all().await;
}
