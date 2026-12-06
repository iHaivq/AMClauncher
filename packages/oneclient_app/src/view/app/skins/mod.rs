use std::path::PathBuf;

use bytes::Bytes;
use freya::elements::image::{ImageHandle, image};
use freya::engine::prelude::{Paint, SkData, SkImage, SkRect, raster_n32_premul};
use freya::prelude::*;
use oneclient_auth::{AccountKind, MinecraftAccount};
use oneclient_core::skins::{
    AccountSkinSettings, ClientCapeKind, ClientSkinChoice, OFFICIAL_CAPES, OfficialCapePreset,
    SavedCapeEntry, SavedSkinEntry, clear_account_client_cape, delete_saved_cape,
    delete_saved_skin, read_saved_cape_bytes, read_saved_skin_bytes, save_custom_cape_png,
    save_skin_png, set_account_client_cape_custom, set_account_client_cape_official,
    set_account_client_skin,
};
use oneclient_mc::{
    MojangCape, MojangSkin, PlayerProfileView, SkinVariant, hide_cape, select_cape,
    set_skin_from_url, store_profile_view, upload_skin,
};
use skia_safe::canvas::SrcRectConstraint;

use crate::components::{
    Avatar, Button, Icon, IconType, PlayerModel, ScrollArea, SwitchSide, TextInput, pill_switch,
};
use crate::hooks::{
    SetDefaultAccountKeys, invalidate_player_cosmetics_queries, loaded_image, settled_or_loading,
    try_accounts, try_default_account, use_account_full_profile, use_accounts, use_cached_image,
    use_current_account, use_local_account_cosmetics, use_set_default_account, use_skins_library,
};
use crate::layout::SearchItem;
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};
use crate::ui::{border_all_color, centered_note};

const PREVIEW_YAW_FRONT: f32 = 0.45;
const PREVIEW_YAW_BACK: f32 = 2.72;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SkinsTab {
    Skins,
    Capes,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SavedAssetKind {
    Skin,
    Cape,
}

#[derive(Clone, PartialEq, Eq)]
struct CosmeticAccount {
    id: uuid::Uuid,
    uid: String,
    is_microsoft: bool,
}

impl CosmeticAccount {
    fn from_account(account: &MinecraftAccount) -> Self {
        Self {
            id: account.id,
            uid: account.id.hyphenated().to_string(),
            is_microsoft: account.kind == AccountKind::Microsoft && !account.needs_sign_in(),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
enum StatusBanner {
    Success(String),
    Error(String),
}

#[derive(Clone)]
struct AliveGuard(std::rc::Rc<std::cell::Cell<bool>>);

impl AliveGuard {
    fn new() -> Self {
        Self(std::rc::Rc::new(std::cell::Cell::new(true)))
    }

    fn mark_dropped(&self) {
        self.0.set(false);
    }

    fn is_alive(&self) -> bool {
        self.0.get()
    }
}

#[derive(PartialEq)]
pub struct Skins;

impl Component for Skins {
    fn render(&self) -> impl IntoElement {
        let current_query = use_current_account();
        let accounts_query = use_accounts();
        let set_default = use_set_default_account();

        let alive = use_hook(AliveGuard::new);
        use_hook({
            let alive = alive.clone();
            move || provide_context(alive)
        });
        let drop_guard = alive.clone();
        use_drop(move || drop_guard.mark_dropped());

        let tab = use_state(|| SkinsTab::Skins);
        let yaw = use_state(|| PREVIEW_YAW_FRONT);
        let upload_name = use_state(String::new);
        let variant = use_state(|| SkinVariant::Classic);
        let busy = use_state(|| false);
        let status = use_state(|| None::<StatusBanner>);

        let active_account = try_default_account(&current_query);
        let accounts = try_accounts(&accounts_query).unwrap_or_default();

        let (uuid_str, is_live_microsoft) = match &active_account {
            Some(acc) => (
                acc.id.hyphenated().to_string(),
                acc.kind == AccountKind::Microsoft && !acc.needs_sign_in(),
            ),
            None => (String::new(), false),
        };

        // Call every top-level query hook unconditionally so first-frame account loading never shifts hook order.
        let profile_query = use_account_full_profile(uuid_str.clone(), is_live_microsoft);
        let local_query = use_local_account_cosmetics(uuid_str);
        let library_query = use_skins_library();

        let Some(account) = active_account else {
            return rect()
                .width(Size::fill())
                .height(Size::fill())
                .center()
                .child(centered_note(
                    "Sign in with Microsoft or create an Offline account in Settings -> Accounts to manage skins and capes.",
                ))
                .into_element();
        };

        let profile_view = settled_or_loading(&profile_query);
        let local_cosmetics = settled_or_loading(&local_query).unwrap_or_default();
        let library = settled_or_loading(&library_query).unwrap_or_default();

        let status_val = status.read().clone();
        let is_busy = *busy.read();
        let active_tab = *tab.read();
        let active_yaw = *yaw.read();
        let chosen_variant = variant.read().clone();

        let cosmetic_account = CosmeticAccount::from_account(&account);

        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .padding(Gaps::new(20., 28., 24., 28.))
            .spacing(16.)
            .child(header_bar(
                &account,
                &accounts,
                set_default,
                active_tab,
                tab,
                yaw,
            ))
            .maybe_child(status_val.as_ref().map(status_banner))
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .content(Content::Flex)
                    .spacing(18.)
                    .child(preview_panel(
                        account.clone(),
                        active_yaw,
                        &local_cosmetics.settings,
                        profile_view.as_ref(),
                        is_busy,
                        yaw,
                        busy,
                        status,
                    ))
                    .child(
                        rect()
                            .vertical()
                            .width(Size::flex(1.0))
                            .height(Size::fill())
                            .content(Content::Flex)
                            .overflow(Overflow::Clip)
                            .corner_radius(rounded(14.))
                            .background(colors::page_elevated())
                            .border(border_all_color(1., colors::component_border()))
                            .padding(Gaps::new_all(18.))
                            .child(match active_tab {
                                SkinsTab::Skins => SkinsTabPanel {
                                    account: cosmetic_account,
                                    profile: profile_view,
                                    local: local_cosmetics.settings,
                                    saved_skins: library.saved_skins,
                                    upload_name,
                                    chosen_variant,
                                    variant,
                                    is_busy,
                                    busy,
                                    status,
                                }
                                .into_element(),
                                SkinsTab::Capes => CapesTabPanel {
                                    account: cosmetic_account,
                                    profile: profile_view,
                                    local: local_cosmetics.settings,
                                    saved_capes: library.saved_capes,
                                    upload_name,
                                    is_busy,
                                    busy,
                                    status,
                                }
                                .into_element(),
                            }),
                    ),
            )
            .into_element()
    }
}

fn header_bar(
    active: &MinecraftAccount,
    accounts: &[MinecraftAccount],
    set_default: crate::hooks::UseSetDefaultAccount,
    active_tab: SkinsTab,
    mut tab: State<SkinsTab>,
    mut yaw: State<f32>,
) -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .main_align(Alignment::SpaceBetween)
        .spacing(16.)
        .child(
            rect()
                .horizontal()
                .cross_align(Alignment::Center)
                .spacing(12.)
                .child(
                    label()
                        .text("Skins & Capes")
                        .font_size(text_size(22.))
                        .font_weight(FontWeight::BOLD)
                        .color(colors::fg_primary()),
                )
                .child(account_kind_pill(active)),
        )
        .child(
            rect()
                .horizontal()
                .cross_align(Alignment::Center)
                .spacing(12.)
                .maybe_child((accounts.len() > 1).then(|| {
                    rect()
                        .horizontal()
                        .spacing(6.)
                        .children(accounts.iter().take(4).map(|acc| {
                            let id = acc.id;
                            let is_active = acc.id == active.id;
                            rect()
                                .horizontal()
                                .cross_align(Alignment::Center)
                                .spacing(6.)
                                .padding(Gaps::new_symmetric(5., 10.))
                                .corner_radius(rounded(999.))
                                .background(if is_active {
                                    colors::brand_surface()
                                } else {
                                    colors::component_bg()
                                })
                                .border(border_all_color(
                                    1.,
                                    if is_active {
                                        colors::brand()
                                    } else {
                                        colors::component_border()
                                    },
                                ))
                                .cursor(CursorIcon::Pointer)
                                .on_press(move |_| {
                                    if !is_active {
                                        set_default.mutate(SetDefaultAccountKeys { id: Some(id) });
                                    }
                                })
                                .child(
                                    Avatar::new(id.to_string())
                                        .width(Size::px(18.))
                                        .height(Size::px(18.)),
                                )
                                .child(
                                    label()
                                        .text(acc.username.clone())
                                        .font_size(text_size(12.))
                                        .color(if is_active {
                                            colors::brand_light()
                                        } else {
                                            colors::fg_secondary()
                                        }),
                                )
                                .into_element()
                        }))
                        .into_element()
                }))
                .child(
                    rect().width(Size::px(210.)).height(Size::px(34.)).child(
                        pill_switch([
                            SwitchSide {
                                label: "Skins",
                                active: active_tab == SkinsTab::Skins,
                                accent: true,
                                on_press: (move |()| {
                                    tab.set(SkinsTab::Skins);
                                    yaw.set(PREVIEW_YAW_FRONT);
                                })
                                .into(),
                            },
                            SwitchSide {
                                label: "Capes",
                                active: active_tab == SkinsTab::Capes,
                                accent: true,
                                on_press: (move |()| {
                                    tab.set(SkinsTab::Capes);
                                    yaw.set(PREVIEW_YAW_BACK);
                                })
                                .into(),
                            },
                        ]),
                    ),
                ),
        )
        .into_element()
}

fn account_kind_pill(account: &MinecraftAccount) -> Element {
    let (text, border, bg, fg) = match account.kind {
        AccountKind::Microsoft if !account.needs_sign_in() => (
            "Mojang + Client-Side",
            colors::brand(),
            colors::brand_surface(),
            colors::brand_light(),
        ),
        AccountKind::Microsoft => (
            "Microsoft (Re-auth Needed)",
            colors::danger(),
            colors::component_bg(),
            colors::danger(),
        ),
        AccountKind::Offline => (
            "Offline (Client-Side)",
            colors::component_border(),
            colors::component_bg(),
            colors::fg_secondary(),
        ),
    };

    rect()
        .padding(Gaps::new_symmetric(4., 10.))
        .corner_radius(rounded(999.))
        .background(bg)
        .border(border_all_color(1., border))
        .child(
            label()
                .text(text)
                .font_size(text_size(11.))
                .font_weight(FontWeight::MEDIUM)
                .color(fg),
        )
        .into_element()
}

fn status_banner(banner: &StatusBanner) -> Element {
    let (msg, icon, color) = match banner {
        StatusBanner::Success(msg) => (msg, IconType::CheckCircle, colors::brand()),
        StatusBanner::Error(msg) => (msg, IconType::AlertCircle, colors::danger()),
    };

    rect()
        .horizontal()
        .width(Size::fill())
        .cross_align(Alignment::Center)
        .spacing(10.)
        .padding(Gaps::new_symmetric(10., 14.))
        .corner_radius(rounded(10.))
        .background(colors::page_elevated())
        .border(border_all_color(1., color))
        .child(Icon::new(icon).size(16.).color(color))
        .child(
            label()
                .text(msg.clone())
                .font_size(text_size(13.))
                .color(colors::fg_primary()),
        )
        .into_element()
}

#[allow(clippy::too_many_arguments)]
fn preview_panel(
    account: MinecraftAccount,
    yaw: f32,
    local: &AccountSkinSettings,
    profile: Option<&PlayerProfileView>,
    busy_val: bool,
    mut yaw_state: State<f32>,
    busy: State<bool>,
    status: State<Option<StatusBanner>>,
) -> Element {
    let uuid = account.id.hyphenated().to_string();
    let skin_label = if let Some(cs) = &local.client_skin {
        format!("Client-Side: {} ({})", cs.name, variant_label(&cs.variant))
    } else if let Some(p) = profile {
        format!(
            "Mojang Account ({})",
            if p.is_slim { "Slim" } else { "Classic" }
        )
    } else {
        "Default Steve/Alex".to_string()
    };

    let cape_label = if let Some(cc) = &local.client_cape {
        format!("Client-Side: {}", cc.name)
    } else if let Some(active) = profile.and_then(|p| p.capes.iter().find(|c| c.state == "ACTIVE")) {
        format!("Mojang Cape: {}", active.alias)
    } else {
        "None".to_string()
    };

    let has_client_skin = local.client_skin.is_some();
    let has_client_cape = local.client_cape.is_some();
    let has_mojang_cape = profile.is_some_and(|p| p.capes.iter().any(|c| c.state == "ACTIVE"));

    let uuid_clear_skin = uuid.clone();
    let account_clear_cape = account.clone();
    let is_back = (yaw - PREVIEW_YAW_BACK).abs() < 1.0;

    rect()
        .vertical()
        .width(Size::px(300.))
        .height(Size::fill())
        .content(Content::Flex)
        .corner_radius(rounded(14.))
        .background(colors::page_elevated())
        .border(border_all_color(1., colors::component_border()))
        .padding(Gaps::new_all(16.))
        .spacing(12.)
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .main_align(Alignment::SpaceBetween)
                .cross_align(Alignment::Center)
                .child(
                    label()
                        .text(account.username.clone())
                        .font_size(text_size(15.))
                        .font_weight(FontWeight::SEMI_BOLD)
                        .color(colors::fg_primary()),
                )
                .child(
                    label()
                        .text("Drag to rotate • Scroll to zoom")
                        .font_size(text_size(11.))
                        .color(colors::fg_muted()),
                ),
        )
        .child(
            rect()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .corner_radius(rounded(12.))
                .background(colors::page())
                .border(border_all_color(1., colors::component_border()))
                .child(
                    PlayerModel::new(uuid)
                        .width(Size::fill())
                        .height(Size::fill())
                        .yaw(yaw)
                        .zoom(1.12),
                ),
        )
        .child(
            rect().width(Size::fill()).height(Size::px(32.)).child(
                pill_switch([
                    SwitchSide {
                        label: "Front",
                        active: !is_back,
                        accent: false,
                        on_press: (move |()| yaw_state.set(PREVIEW_YAW_FRONT)).into(),
                    },
                    SwitchSide {
                        label: "Back (Cape)",
                        active: is_back,
                        accent: false,
                        on_press: (move |()| yaw_state.set(PREVIEW_YAW_BACK)).into(),
                    },
                ]),
            ),
        )
        .child(
            rect()
                .vertical()
                .width(Size::fill())
                .spacing(6.)
                .padding(Gaps::new_all(12.))
                .corner_radius(rounded(10.))
                .background(colors::component_bg())
                .child(summary_row("Active Skin", &skin_label))
                .child(summary_row("Active Cape", &cape_label)),
        )
        .maybe_child((has_client_skin || has_client_cape || has_mojang_cape).then(|| {
            rect()
                .vertical()
                .width(Size::fill())
                .spacing(6.)
                .maybe_child(has_client_skin.then(|| {
                    let u = uuid_clear_skin.clone();
                    Button::new()
                        .secondary()
                        .small()
                        .width(Size::fill())
                        .disabled(busy_val)
                        .text("Use Account Default Skin")
                        .on_press(move |_| {
                            let u = u.clone();
                            run_cosmetic_task(busy, status, "Reverted to account default skin.", async move {
                                set_account_client_skin(&u, None).await?;
                                Ok(())
                            });
                        })
                        .into_element()
                }))
                .maybe_child((has_client_cape || has_mojang_cape).then(|| {
                    let acc = account_clear_cape.clone();
                    let clears_client = has_client_cape;
                    Button::new()
                        .secondary()
                        .small()
                        .width(Size::fill())
                        .disabled(busy_val)
                        .text(if clears_client {
                            "Remove Active Cape"
                        } else {
                            "Hide Mojang Cape"
                        })
                        .on_press(move |_| {
                            let acc = acc.clone();
                            let uid = acc.id.hyphenated().to_string();
                            run_cosmetic_task(busy, status, "Cape removed.", async move {
                                if clears_client {
                                    clear_account_client_cape(&uid).await?;
                                } else {
                                    let state = crate::launcher::state()?;
                                    let authed = state.auth.account_for_launch(acc.id).await?;
                                    let updated = hide_cape(&state.services.requester, &authed.access_token).await?;
                                    store_profile_view(&uid, updated).await;
                                }
                                Ok(())
                            });
                        })
                        .into_element()
                }))
                .into_element()
        }))
        .into_element()
}

fn summary_row(title: &str, value: &str) -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .main_align(Alignment::SpaceBetween)
        .cross_align(Alignment::Center)
        .spacing(8.)
        .child(
            label()
                .text(title.to_string())
                .font_size(text_size(11.))
                .color(colors::fg_muted()),
        )
        .child(
            label()
                .text(value.to_string())
                .font_size(text_size(11.))
                .font_weight(FontWeight::MEDIUM)
                .max_lines(1)
                .color(colors::fg_primary()),
        )
        .into_element()
}

#[derive(PartialEq)]
struct SkinsTabPanel {
    account: CosmeticAccount,
    profile: Option<PlayerProfileView>,
    local: AccountSkinSettings,
    saved_skins: Vec<SavedSkinEntry>,
    upload_name: State<String>,
    chosen_variant: SkinVariant,
    variant: State<SkinVariant>,
    is_busy: bool,
    busy: State<bool>,
    status: State<Option<StatusBanner>>,
}

impl Component for SkinsTabPanel {
    fn render(&self) -> impl IntoElement {
        let alive = use_hook(try_consume_context::<AliveGuard>);
        let is_microsoft = self.account.is_microsoft;
        let active_client_skin_id = self.local.client_skin.as_ref().and_then(|s| s.id.as_deref());
        let name_for_upload = self.upload_name;
        let uuid = self.account.uid.clone();
        let chosen_variant = self.chosen_variant.clone();
        let mut variant = self.variant;
        let busy = self.busy;
        let status = self.status;
        let is_busy = self.is_busy;

        let mut sections: Vec<Element> = Vec::new();

        sections.push(
            rect()
                .vertical()
                .width(Size::fill())
                .spacing(10.)
                .padding(Gaps::new_all(14.))
                .corner_radius(rounded(12.))
                .background(colors::component_bg())
                .border(border_all_color(1., colors::component_border()))
                .child(
                    label()
                        .text("Upload Custom Skin (PNG / WebP / JPEG)")
                        .font_size(text_size(14.))
                        .font_weight(FontWeight::SEMI_BOLD)
                        .color(colors::fg_primary()),
                )
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .content(Content::Flex)
                        .cross_align(Alignment::Center)
                        .spacing(10.)
                        .child(
                            rect().width(Size::flex(1.0)).min_width(Size::px(0.)).child(
                                TextInput::new(self.upload_name)
                                    .placeholder("Optional skin name...")
                                    .height(Size::px(34.)),
                            ),
                        )
                        .child(
                            rect().width(Size::px(170.)).height(Size::px(34.)).child(
                                pill_switch([
                                    SwitchSide {
                                        label: "Classic",
                                        active: chosen_variant == SkinVariant::Classic,
                                        accent: true,
                                        on_press: (move |()| variant.set(SkinVariant::Classic)).into(),
                                    },
                                    SwitchSide {
                                        label: "Slim",
                                        active: chosen_variant == SkinVariant::Slim,
                                        accent: true,
                                        on_press: (move |()| variant.set(SkinVariant::Slim)).into(),
                                    },
                                ]),
                            ),
                        )
                        .child(
                            Button::new()
                                .primary()
                                .disabled(is_busy)
                                .child(Icon::new(IconType::Plus).size(15.))
                                .text("Upload PNG")
                                .on_press(move |_| {
                                    let uid = uuid.clone();
                                    let name_draft = name_for_upload.read().clone();
                                    pick_and_save_skin(
                                        name_draft,
                                        chosen_variant.clone(),
                                        uid,
                                        busy,
                                        status,
                                        name_for_upload,
                                        alive.clone(),
                                    );
                                }),
                        ),
                )
                .into_element(),
        );

        if let Some(p) = &self.profile
            && is_microsoft
            && !p.skins.is_empty()
        {
            sections.push(section_title("Mojang Account Skins"));
            sections.push(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::wrap_spacing(10.))
                    .spacing(10.)
                    .children(p.skins.iter().map(|s| {
                        MojangSkinCard {
                            key: DiffKey::from(&s.id),
                            account: self.account.clone(),
                            skin: s.clone(),
                            mojang_is_authoritative: self.local.client_skin.is_none(),
                            is_busy,
                            busy,
                            status,
                        }
                        .into_element()
                    }))
                    .into_element(),
            );
        }

        sections.push(section_title("Saved Custom Skins"));
        if self.saved_skins.is_empty() {
            sections.push(
                rect()
                    .width(Size::fill())
                    .padding(Gaps::new_all(20.))
                    .corner_radius(rounded(10.))
                    .background(colors::component_bg())
                    .child(
                        label()
                            .text("No uploaded skins yet. Click Upload PNG above to add one.")
                            .font_size(text_size(12.))
                            .color(colors::fg_secondary()),
                    )
                    .into_element(),
            );
        } else {
            sections.push(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::wrap_spacing(10.))
                    .spacing(10.)
                    .children(self.saved_skins.iter().map(|entry| {
                        let active_client = active_client_skin_id == Some(entry.id.as_str());
                        SavedSkinCard {
                            key: DiffKey::from(&entry.id),
                            account: self.account.clone(),
                            entry: entry.clone(),
                            is_microsoft,
                            active_client,
                            is_busy,
                            busy,
                            status,
                        }
                        .into_element()
                    }))
                    .into_element(),
            );
        }

        ScrollArea::new()
            .width(Size::fill())
            .height(Size::fill())
            .scrollbar_gutter(true)
            .child(
                rect()
                    .vertical()
                    .width(Size::fill())
                    .spacing(14.)
                    .children(sections),
            )
    }
}

#[derive(PartialEq)]
struct MojangSkinCard {
    key: DiffKey,
    account: CosmeticAccount,
    skin: MojangSkin,
    mojang_is_authoritative: bool,
    is_busy: bool,
    busy: State<bool>,
    status: State<Option<StatusBanner>>,
}

impl KeyExt for MojangSkinCard {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for MojangSkinCard {
    fn render(&self) -> impl IntoElement {
        let active = self.mojang_is_authoritative && self.skin.state == "ACTIVE";
        let img_query = use_cached_image(Some(self.skin.url.clone()), 256);
        let img_bytes = loaded_image(Some(&self.skin.url), &img_query).map(|(_, b)| b);
        let uid = self.account.uid.clone();
        let account = self.account.clone();
        let skin = self.skin.clone();
        let busy = self.busy;
        let status = self.status;

        rect()
            .vertical()
            .width(Size::px(220.))
            .spacing(10.)
            .padding(Gaps::new_all(12.))
            .corner_radius(rounded(12.))
            .background(if active {
                colors::brand_surface()
            } else {
                colors::component_bg()
            })
            .border(border_all_color(
                1.,
                if active {
                    colors::brand()
                } else {
                    colors::component_border()
                },
            ))
            .child(
                rect()
                    .horizontal()
                    .cross_align(Alignment::Center)
                    .spacing(10.)
                    .child(PixelCropThumb {
                        bytes: img_bytes,
                        crop: [8, 8, 8, 8],
                        width: 40.,
                        height: 40.,
                    })
                    .child(
                        rect()
                            .vertical()
                            .spacing(2.)
                            .child(
                                label()
                                    .text(format!("Mojang ({})", variant_label(&skin.variant)))
                                    .font_size(text_size(13.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .color(colors::fg_primary()),
                            )
                            .child(
                                label()
                                    .text(if active {
                                        "Active on Account"
                                    } else {
                                        "Available"
                                    })
                                    .font_size(text_size(11.))
                                    .color(if active {
                                        colors::brand_light()
                                    } else {
                                        colors::fg_muted()
                                    }),
                            ),
                    ),
            )
            .child(
                Button::new()
                    .secondary()
                    .small()
                    .width(Size::fill())
                    .disabled(self.is_busy || active)
                    .text(if active {
                        "Active"
                    } else {
                        "Equip on Mojang"
                    })
                    .on_press(move |_| {
                        let acc = account.clone();
                        let skin_url = skin.url.clone();
                        let skin_var = skin.variant.clone();
                        let uid = uid.clone();
                        run_cosmetic_task(busy, status, "Applied skin to Mojang account.", async move {
                            let state = crate::launcher::state()?;
                            let authed = state.auth.account_for_launch(acc.id).await?;
                            let updated = set_skin_from_url(
                                &state.services.requester,
                                &authed.access_token,
                                &skin_url,
                                skin_var,
                            )
                            .await?;
                            set_account_client_skin(&uid, None).await?;
                            store_profile_view(&uid, updated).await;
                            Ok(())
                        });
                    }),
            )
    }
}

#[derive(PartialEq)]
struct SavedSkinCard {
    key: DiffKey,
    account: CosmeticAccount,
    entry: SavedSkinEntry,
    is_microsoft: bool,
    active_client: bool,
    is_busy: bool,
    busy: State<bool>,
    status: State<Option<StatusBanner>>,
}

impl KeyExt for SavedSkinCard {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for SavedSkinCard {
    fn render(&self) -> impl IntoElement {
        let thumb = use_saved_asset_bytes(SavedAssetKind::Skin, &self.entry.file_name);
        let uid = self.account.uid.clone();
        let entry = self.entry.clone();
        let account = self.account.clone();
        let busy = self.busy;
        let status = self.status;

        rect()
            .vertical()
            .width(Size::px(240.))
            .spacing(10.)
            .padding(Gaps::new_all(12.))
            .corner_radius(rounded(12.))
            .background(if self.active_client {
                colors::brand_surface()
            } else {
                colors::component_bg()
            })
            .border(border_all_color(
                1.,
                if self.active_client {
                    colors::brand()
                } else {
                    colors::component_border()
                },
            ))
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .spacing(10.)
                    .child(PixelCropThumb {
                        bytes: thumb,
                        crop: [8, 8, 8, 8],
                        width: 40.,
                        height: 40.,
                    })
                    .child(
                        rect()
                            .vertical()
                            .width(Size::flex(1.0))
                            .min_width(Size::px(0.))
                            .spacing(2.)
                            .child(
                                label()
                                    .text(entry.name.clone())
                                    .font_size(text_size(13.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .max_lines(1)
                                    .color(colors::fg_primary()),
                            )
                            .child(
                                label()
                                    .text(format!("{} arms", variant_label(&entry.variant)))
                                    .font_size(text_size(11.))
                                    .color(colors::fg_muted()),
                            ),
                    )
                    .child({
                        let del_id = entry.id.clone();
                        Button::new()
                            .ghost()
                            .icon()
                            .small()
                            .disabled(self.is_busy)
                            .tooltip("Delete skin")
                            .child(Icon::new(IconType::Trash01).size(14.).color(colors::fg_muted()))
                            .on_press(move |_| {
                                let del_id = del_id.clone();
                                run_cosmetic_task(busy, status, "Deleted saved skin.", async move {
                                    delete_saved_skin(&del_id).await
                                });
                            })
                    }),
            )
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .spacing(6.)
                    .maybe_child(self.is_microsoft.then(|| {
                        let acc = account.clone();
                        let file_name = entry.file_name.clone();
                        let skin_var = entry.variant.clone();
                        let uid = uid.clone();
                        Button::new()
                            .primary()
                            .small()
                            .width(Size::flex(1.0))
                            .disabled(self.is_busy)
                            .text("Apply to Mojang")
                            .on_press(move |_| {
                                let acc = acc.clone();
                                let file_name = file_name.clone();
                                let skin_var = skin_var.clone();
                                let uid = uid.clone();
                                run_cosmetic_task(busy, status, "Uploaded skin to Mojang account!", async move {
                                    let Some(png) = read_saved_skin_bytes(&file_name).await else {
                                        return Err(oneclient_core::LauncherError::SkinConfig(
                                            "Saved skin file missing".to_string(),
                                        ));
                                    };
                                    let dims = image::load_from_memory(&png).map(|img| (img.width(), img.height()));
                                    if let Ok((w, h)) = dims
                                        && !matches!((w, h), (64, 64) | (64, 32))
                                    {
                                        return Err(oneclient_core::LauncherError::SkinConfig(format!(
                                            "Mojang accounts only accept 64x64 or 64x32 skins (this skin is {w}x{h}). Use Client-Side to equip HD skins in-game!"
                                        )));
                                    }
                                    let state = crate::launcher::state()?;
                                    let authed = state.auth.account_for_launch(acc.id).await?;
                                    let updated = upload_skin(
                                        &state.services.requester,
                                        &authed.access_token,
                                        png,
                                        skin_var,
                                    )
                                    .await?;
                                    set_account_client_skin(&uid, None).await?;
                                    store_profile_view(&uid, updated).await;
                                    Ok(())
                                });
                            })
                            .into_element()
                    }))
                    .child({
                        let uid = uid.clone();
                        let choice = ClientSkinChoice {
                            id: Some(entry.id.clone()),
                            name: entry.name.clone(),
                            file_name: entry.file_name.clone(),
                            variant: entry.variant.clone(),
                        };
                        let active_client = self.active_client;
                        let is_microsoft = self.is_microsoft;
                        Button::new()
                            .secondary()
                            .small()
                            .width(Size::flex(1.0))
                            .disabled(self.is_busy || active_client)
                            .text(if active_client {
                                "Equipped (Client)"
                            } else if is_microsoft {
                                "Client-Side"
                            } else {
                                "Equip Skin"
                            })
                            .on_press(move |_| {
                                let uid = uid.clone();
                                let choice = choice.clone();
                                run_cosmetic_task(busy, status, "Equipped client-side skin.", async move {
                                    set_account_client_skin(&uid, Some(choice)).await
                                });
                            })
                    }),
            )
    }
}

#[derive(PartialEq)]
struct CapesTabPanel {
    account: CosmeticAccount,
    profile: Option<PlayerProfileView>,
    local: AccountSkinSettings,
    saved_capes: Vec<SavedCapeEntry>,
    upload_name: State<String>,
    is_busy: bool,
    busy: State<bool>,
    status: State<Option<StatusBanner>>,
}

impl Component for CapesTabPanel {
    fn render(&self) -> impl IntoElement {
        let alive = use_hook(try_consume_context::<AliveGuard>);
        let is_microsoft = self.account.is_microsoft;
        let uid = self.account.uid.clone();
        let name_for_upload = self.upload_name;
        let is_busy = self.is_busy;
        let busy = self.busy;
        let status = self.status;

        let mut sections: Vec<Element> = Vec::new();

        sections.push(section_title("Custom Uploaded Capes (Client-Side)"));
        sections.push(
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .cross_align(Alignment::Center)
                .spacing(10.)
                .padding(Gaps::new_all(12.))
                .corner_radius(rounded(10.))
                .background(colors::component_bg())
                .border(border_all_color(1., colors::component_border()))
                .child(
                    rect().width(Size::flex(1.0)).min_width(Size::px(0.)).child(
                        TextInput::new(self.upload_name)
                            .placeholder("Optional cape name (PNG / WebP / JPEG)...")
                            .height(Size::px(34.)),
                    ),
                )
                .child(
                    Button::new()
                        .primary()
                        .disabled(is_busy)
                        .child(Icon::new(IconType::Plus).size(15.))
                        .text("Upload Cape PNG")
                        .on_press(move |_| {
                            let draft = name_for_upload.read().clone();
                            let u = uid.clone();
                            pick_and_save_cape(
                                draft,
                                u,
                                busy,
                                status,
                                name_for_upload,
                                alive.clone(),
                            );
                        }),
                )
                .into_element(),
        );

        if !self.saved_capes.is_empty() {
            let uid2 = self.account.uid.clone();
            sections.push(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::wrap_spacing(10.))
                    .spacing(10.)
                    .children(self.saved_capes.iter().map(|entry| {
                        let active = self.local.client_cape.as_ref().is_some_and(|c| {
                            c.kind == ClientCapeKind::Custom && c.id == entry.id
                        });
                        CustomCapeCard {
                            key: DiffKey::from(&entry.id),
                            uid: uid2.clone(),
                            entry: entry.clone(),
                            active,
                            is_busy,
                            busy,
                            status,
                        }
                        .into_element()
                    }))
                    .into_element(),
            );
        }

        if let Some(p) = &self.profile
            && is_microsoft
        {
            sections.push(section_title("Your Owned Mojang Capes"));
            if p.capes.is_empty() {
                sections.push(
                    rect()
                        .width(Size::fill())
                        .padding(Gaps::new_all(12.))
                        .corner_radius(rounded(10.))
                        .background(colors::component_bg())
                        .child(
                            label()
                                .text("This Microsoft account doesn't own any Mojang capes yet — pick any official cape for free below!")
                                .font_size(text_size(12.))
                                .color(colors::fg_secondary()),
                        )
                        .into_element(),
                );
            } else {
                sections.push(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .content(Content::wrap_spacing(10.))
                        .spacing(10.)
                        .children(p.capes.iter().map(|cape| {
                            OwnedMojangCapeCard {
                                key: DiffKey::from(&cape.id),
                                account: self.account.clone(),
                                cape: cape.clone(),
                                mojang_is_authoritative: self.local.client_cape.is_none(),
                                is_busy,
                                busy,
                                status,
                            }
                            .into_element()
                        }))
                        .into_element(),
                );
            }
        }

        let official_uid = self.account.uid.clone();
        sections.push(section_title("Official Minecraft Capes (Free Client-Side)"));
        sections.push(
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::wrap_spacing(10.))
                .spacing(10.)
                .children(OFFICIAL_CAPES.iter().map(|preset| {
                    let active = self.local.client_cape.as_ref().is_some_and(|c| {
                        c.kind == ClientCapeKind::OfficialPreset && c.id == preset.id
                    });
                    OfficialCapeCard {
                        key: DiffKey::from(&preset.id),
                        uid: official_uid.clone(),
                        preset,
                        active,
                        is_busy,
                        busy,
                        status,
                    }
                    .into_element()
                }))
                .into_element(),
        );

        sections.push(
            label()
                .text("Note: Mojang changes apply across servers immediately. Free official and custom capes apply client-side in-game via CustomSkinLoader (Fabric, Forge, NeoForge, Quilt).")
                .font_size(text_size(11.))
                .color(colors::fg_muted())
                .into_element(),
        );

        ScrollArea::new()
            .width(Size::fill())
            .height(Size::fill())
            .scrollbar_gutter(true)
            .child(
                rect()
                    .vertical()
                    .width(Size::fill())
                    .spacing(12.)
                    .children(sections),
            )
    }
}

#[derive(PartialEq)]
struct OwnedMojangCapeCard {
    key: DiffKey,
    account: CosmeticAccount,
    cape: MojangCape,
    mojang_is_authoritative: bool,
    is_busy: bool,
    busy: State<bool>,
    status: State<Option<StatusBanner>>,
}

impl KeyExt for OwnedMojangCapeCard {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for OwnedMojangCapeCard {
    fn render(&self) -> impl IntoElement {
        let active = self.mojang_is_authoritative && self.cape.state == "ACTIVE";
        let img_query = use_cached_image(Some(self.cape.url.clone()), 256);
        let img_bytes = loaded_image(Some(&self.cape.url), &img_query).map(|(_, b)| b);
        let uid = self.account.uid.clone();
        let account = self.account.clone();
        let cape_id = self.cape.id.clone();
        let busy = self.busy;
        let status = self.status;

        cape_card_shell(
            self.cape.alias.clone(),
            "Mojang Owned".to_string(),
            img_bytes,
            active,
            None,
            Button::new()
                .primary()
                .small()
                .width(Size::fill())
                .disabled(self.is_busy || active)
                .text(if active { "Equipped" } else { "Equip on Mojang" })
                .on_press(move |_| {
                    let acc = account.clone();
                    let cape_id = cape_id.clone();
                    let uid = uid.clone();
                    run_cosmetic_task(busy, status, "Equipped Mojang cape.", async move {
                        let state = crate::launcher::state()?;
                        let authed = state.auth.account_for_launch(acc.id).await?;
                        let updated =
                            select_cape(&state.services.requester, &authed.access_token, &cape_id)
                                .await?;
                        clear_account_client_cape(&uid).await?;
                        store_profile_view(&uid, updated).await;
                        Ok(())
                    });
                })
                .into_element(),
        )
    }
}

#[derive(PartialEq)]
struct OfficialCapeCard {
    key: DiffKey,
    uid: String,
    preset: &'static OfficialCapePreset,
    active: bool,
    is_busy: bool,
    busy: State<bool>,
    status: State<Option<StatusBanner>>,
}

impl KeyExt for OfficialCapeCard {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for OfficialCapeCard {
    fn render(&self) -> impl IntoElement {
        let url = self.preset.texture_url();
        let img_query = use_cached_image(Some(url.clone()), 256);
        let img_bytes = loaded_image(Some(&url), &img_query).map(|(_, b)| b);
        let uid = self.uid.clone();
        let preset_id = self.preset.id;
        let active = self.active;
        let busy = self.busy;
        let status = self.status;

        cape_card_shell(
            self.preset.name.to_string(),
            format!("{} • Client-Side", self.preset.year_note),
            img_bytes,
            active,
            None,
            Button::new()
                .secondary()
                .small()
                .width(Size::fill())
                .disabled(self.is_busy || active)
                .text(if active { "Equipped Free" } else { "Equip Free" })
                .on_press(move |_| {
                    let uid = uid.clone();
                    run_cosmetic_task(busy, status, "Equipped official cape (client-side).", async move {
                        let state = crate::launcher::state()?;
                        set_account_client_cape_official(&state.services.requester, &uid, preset_id).await
                    });
                })
                .into_element(),
        )
    }
}

#[derive(PartialEq)]
struct CustomCapeCard {
    key: DiffKey,
    uid: String,
    entry: SavedCapeEntry,
    active: bool,
    is_busy: bool,
    busy: State<bool>,
    status: State<Option<StatusBanner>>,
}

impl KeyExt for CustomCapeCard {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for CustomCapeCard {
    fn render(&self) -> impl IntoElement {
        let thumb = use_saved_asset_bytes(SavedAssetKind::Cape, &self.entry.file_name);
        let del_id = self.entry.id.clone();
        let uid = self.uid.clone();
        let cape_id = self.entry.id.clone();
        let active = self.active;
        let busy = self.busy;
        let status = self.status;

        let delete_btn = Button::new()
            .ghost()
            .icon()
            .small()
            .disabled(self.is_busy)
            .tooltip("Delete cape")
            .child(Icon::new(IconType::Trash01).size(14.).color(colors::fg_muted()))
            .on_press(move |_| {
                let del_id = del_id.clone();
                run_cosmetic_task(busy, status, "Deleted custom cape.", async move {
                    delete_saved_cape(&del_id).await
                });
            })
            .into_element();

        cape_card_shell(
            self.entry.name.clone(),
            "Custom • Client-Side".to_string(),
            thumb,
            active,
            Some(delete_btn),
            Button::new()
                .secondary()
                .small()
                .width(Size::fill())
                .disabled(self.is_busy || active)
                .text(if active { "Equipped" } else { "Equip Cape" })
                .on_press(move |_| {
                    let uid = uid.clone();
                    let cape_id = cape_id.clone();
                    run_cosmetic_task(busy, status, "Equipped custom cape (client-side).", async move {
                        set_account_client_cape_custom(&uid, &cape_id).await
                    });
                })
                .into_element(),
        )
    }
}

fn cape_card_shell(
    title: String,
    subtitle: String,
    thumb: Option<Bytes>,
    active: bool,
    header_action: Option<Element>,
    action: Element,
) -> Element {
    rect()
        .vertical()
        .width(Size::px(220.))
        .spacing(10.)
        .padding(Gaps::new_all(12.))
        .corner_radius(rounded(12.))
        .background(if active {
            colors::brand_surface()
        } else {
            colors::component_bg()
        })
        .border(border_all_color(
            1.,
            if active {
                colors::brand()
            } else {
                colors::component_border()
            },
        ))
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .cross_align(Alignment::Center)
                .spacing(10.)
                .child(PixelCropThumb {
                    bytes: thumb,
                    crop: [1, 1, 10, 16],
                    width: 30.,
                    height: 48.,
                })
                .child(
                    rect()
                        .vertical()
                        .width(Size::flex(1.0))
                        .min_width(Size::px(0.))
                        .spacing(2.)
                        .child(
                            label()
                                .text(title)
                                .font_size(text_size(13.))
                                .font_weight(FontWeight::MEDIUM)
                                .max_lines(1)
                                .color(colors::fg_primary()),
                        )
                        .child(
                            label()
                                .text(subtitle)
                                .font_size(text_size(11.))
                                .max_lines(1)
                                .color(if active {
                                    colors::brand_light()
                                } else {
                                    colors::fg_muted()
                                }),
                        ),
                )
                .maybe_child(header_action),
        )
        .child(action)
        .into_element()
}

fn section_title(title: &str) -> Element {
    label()
        .text(title.to_string())
        .font_size(text_size(13.))
        .font_weight(FontWeight::SEMI_BOLD)
        .color(colors::fg_secondary())
        .into_element()
}

fn variant_label(v: &SkinVariant) -> &'static str {
    match v {
        SkinVariant::Classic => "Classic",
        SkinVariant::Slim => "Slim",
    }
}

#[derive(PartialEq)]
struct PixelCropThumb {
    bytes: Option<Bytes>,
    crop: [i32; 4],
    width: f32,
    height: f32,
}

impl Component for PixelCropThumb {
    fn render(&self) -> impl IntoElement {
        let mut cache = use_state(|| None::<(Bytes, ImageHandle)>);

        let handle = match &self.bytes {
            Some(bytes) => {
                let cached = cache.peek().clone();
                match cached {
                    Some((prev, handle)) if prev == *bytes => Some(handle),
                    _ => {
                        let next = crop_thumbnail(bytes, self.crop);
                        if let Some(handle) = &next {
                            cache.set(Some((bytes.clone(), handle.clone())));
                        }
                        next
                    }
                }
            }
            None => None,
        };

        rect()
            .width(Size::px(self.width))
            .height(Size::px(self.height))
            .corner_radius(rounded(6.))
            .background(colors::page())
            .border(border_all_color(1., colors::component_border()))
            .overflow(Overflow::Clip)
            .maybe_child(handle.map(|holder| {
                image(holder)
                    .width(Size::fill())
                    .height(Size::fill())
                    .aspect_ratio(AspectRatio::None)
                    .sampling_mode(SamplingMode::Nearest)
            }))
    }
}

fn crop_thumbnail(bytes: &Bytes, crop: [i32; 4]) -> Option<ImageHandle> {
    let data = unsafe { SkData::new_bytes(bytes) };
    let img = SkImage::from_encoded(data)?;
    let img = img.make_raster_image(None, None).unwrap_or(img);
    let img_w = img.width().max(1) as f32;
    let img_h = img.height().max(1) as f32;

    let scale = (img_w / 64.0).max(1.0);
    let sx = (crop[0] as f32 * scale).clamp(0.0, (img_w - 1.0).max(0.0));
    let sy = (crop[1] as f32 * scale).clamp(0.0, (img_h - 1.0).max(0.0));
    let sw = (crop[2] as f32 * scale).clamp(1.0, (img_w - sx).max(1.0));
    let sh = (crop[3] as f32 * scale).clamp(1.0, (img_h - sy).max(1.0));

    let dst_w = (sw.round() as i32).max(1);
    let dst_h = (sh.round() as i32).max(1);
    let mut surface = raster_n32_premul((dst_w, dst_h))?;
    surface.canvas().draw_image_rect(
        &img,
        Some((&SkRect::from_xywh(sx, sy, sw, sh), SrcRectConstraint::Fast)),
        SkRect::from_wh(dst_w as f32, dst_h as f32),
        &Paint::default(),
    );
    let snapshot = surface.image_snapshot();
    Some(ImageHandle::new(snapshot, bytes.clone()))
}

fn use_saved_asset_bytes(kind: SavedAssetKind, file_name: &str) -> Option<Bytes> {
    let mut bytes = use_state(|| None::<Bytes>);
    let key = (kind, file_name.to_string());
    use_side_effect_with_deps(&key, move |(kind, name)| {
        let kind = *kind;
        let name = name.clone();
        spawn(async move {
            let loaded = crate::launcher::off_ui(async move {
                match kind {
                    SavedAssetKind::Skin => read_saved_skin_bytes(&name).await,
                    SavedAssetKind::Cape => {
                        read_saved_cape_bytes(ClientCapeKind::Custom, &name).await
                    }
                }
            })
            .await
            .map(Bytes::from);
            bytes.set(loaded);
        });
    });
    bytes.read().clone()
}

fn run_cosmetic_task<F>(
    mut busy: State<bool>,
    mut status: State<Option<StatusBanner>>,
    success_msg: &'static str,
    fut: F,
) where
    F: std::future::Future<Output = oneclient_core::LauncherResult<()>> + Send + 'static,
{
    if *busy.peek() {
        return;
    }
    busy.set(true);
    status.set(None);
    spawn(async move {
        let res = crate::launcher::off_ui(fut).await;
        match res {
            Ok(()) => {
                invalidate_player_cosmetics_queries().await;
                status.set(Some(StatusBanner::Success(success_msg.to_string())));
            }
            Err(err) => {
                status.set(Some(StatusBanner::Error(format!("{err:#}"))));
            }
        }
        busy.set(false);
    });
}

fn pick_cosmetic_and_apply<F, Fut>(
    dialog_title: &'static str,
    name_draft: String,
    success_msg: &'static str,
    mut busy: State<bool>,
    mut status: State<Option<StatusBanner>>,
    mut name_input: State<String>,
    alive: Option<AliveGuard>,
    apply_fn: F,
) where
    F: FnOnce(String, Vec<u8>) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = oneclient_core::LauncherResult<()>> + Send + 'static,
{
    if *busy.peek() {
        return;
    }
    busy.set(true);
    status.set(None);
    spawn_in_window(async move {
        let still_alive = || alive.as_ref().is_none_or(AliveGuard::is_alive);
        let picked = rfd::AsyncFileDialog::new()
            .set_title(dialog_title)
            .add_filter("Image files", &["png", "webp", "jpg", "jpeg"])
            .add_filter("All files", &["*"])
            .pick_file()
            .await;

        let Some(file) = picked else {
            if still_alive() {
                busy.set(false);
            }
            return;
        };

        let path = file.path().to_path_buf();
        let label_name = fallback_file_stem(&name_draft, &path);
        let fallback_bytes = if path.as_os_str().is_empty() {
            Some(file.read().await)
        } else {
            None
        };

        let res = crate::launcher::off_ui(async move {
            let bytes = match fallback_bytes {
                Some(bytes) => bytes,
                None => tokio::fs::read(&path).await.map_err(|err| {
                    oneclient_core::LauncherError::SkinConfig(format!(
                        "Failed to read selected file {}: {err}",
                        path.display()
                    ))
                })?,
            };
            apply_fn(label_name, bytes).await
        })
        .await;

        if res.is_ok() {
            invalidate_player_cosmetics_queries().await;
        }
        if still_alive() {
            match res {
                Ok(()) => {
                    name_input.set(String::new());
                    status.set(Some(StatusBanner::Success(success_msg.to_string())));
                }
                Err(err) => status.set(Some(StatusBanner::Error(format!("{err:#}")))),
            }
            busy.set(false);
        }
    });
}

fn pick_and_save_skin(
    name_draft: String,
    variant: SkinVariant,
    uid: String,
    busy: State<bool>,
    status: State<Option<StatusBanner>>,
    name_input: State<String>,
    alive: Option<AliveGuard>,
) {
    pick_cosmetic_and_apply(
        "Choose Minecraft Skin (PNG, WebP, or JPEG)",
        name_draft,
        "Uploaded and equipped custom skin (client-side).",
        busy,
        status,
        name_input,
        alive,
        move |label_name, bytes| async move {
            let saved = save_skin_png(label_name, &bytes, variant).await?;
            set_account_client_skin(
                &uid,
                Some(ClientSkinChoice {
                    id: Some(saved.id),
                    name: saved.name,
                    file_name: saved.file_name,
                    variant: saved.variant,
                }),
            )
            .await?;
            Ok(())
        },
    );
}

fn pick_and_save_cape(
    name_draft: String,
    uid: String,
    busy: State<bool>,
    status: State<Option<StatusBanner>>,
    name_input: State<String>,
    alive: Option<AliveGuard>,
) {
    pick_cosmetic_and_apply(
        "Choose Minecraft Cape (PNG, WebP, or JPEG)",
        name_draft,
        "Uploaded and equipped custom cape (client-side).",
        busy,
        status,
        name_input,
        alive,
        move |label_name, bytes| async move {
            let saved = save_custom_cape_png(label_name, &bytes).await?;
            set_account_client_cape_custom(&uid, &saved.id).await?;
            Ok(())
        },
    );
}

fn fallback_file_stem(draft: &str, path: &std::path::Path) -> String {
    let trimmed = draft.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    PathBuf::from(path)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Custom".to_string())
}

inventory::submit! {
    SearchItem {
        id: "nav.skins",
        icon: IconType::Brush01,
        title: "oneclient.wardrobe.title",
        description: "oneclient.layout.search.nav.wardrobe.description",
        keywords: &["skin", "cape", "skins", "capes", "mojang", "alex", "steve"],
        route: Route::Skins {},
    }
}

#[cfg(test)]
mod tests {
    use freya_testing::prelude::*;

    use super::*;

    fn test_png(width: u32, height: u32) -> Bytes {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(width, height, image::Rgba([229, 181, 47, 255]))
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        Bytes::from(out.into_inner())
    }

    #[test]
    fn crop_thumbnail_handles_valid_and_degenerate_inputs() {
        assert!(crop_thumbnail(&Bytes::new(), [1, 1, 10, 16]).is_none());
        assert!(crop_thumbnail(&test_png(64, 64), [8, 8, 8, 8]).is_some());
        assert!(crop_thumbnail(&test_png(64, 32), [1, 1, 10, 16]).is_some());
        assert!(crop_thumbnail(&test_png(22, 17), [1, 1, 10, 16]).is_some());
    }

    #[test]
    fn switching_between_skins_and_capes_panels_does_not_panic() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let _guard = rt.enter();

        fn app() -> Element {
            let mut tab = use_state(|| SkinsTab::Skins);
            let upload_name = use_state(String::new);
            let variant = use_state(|| SkinVariant::Classic);
            let busy = use_state(|| false);
            let status = use_state(|| None::<StatusBanner>);
            let account = CosmeticAccount {
                id: uuid::Uuid::nil(),
                uid: uuid::Uuid::nil().hyphenated().to_string(),
                is_microsoft: false,
            };

            let active = *tab.read();
            rect()
                .vertical()
                .width(Size::px(900.))
                .height(Size::px(700.))
                .child(
                    rect()
                        .width(Size::px(120.))
                        .height(Size::px(40.))
                        .on_press(move |_| {
                            let next = match *tab.peek() {
                                SkinsTab::Skins => SkinsTab::Capes,
                                SkinsTab::Capes => SkinsTab::Skins,
                            };
                            tab.set(next);
                        })
                        .child(label().text("SwitchTab")),
                )
                .child(
                    PlayerModel::new(uuid::Uuid::nil().to_string())
                        .width(Size::px(120.))
                        .height(Size::px(180.))
                        .yaw(if active == SkinsTab::Capes {
                            PREVIEW_YAW_BACK
                        } else {
                            PREVIEW_YAW_FRONT
                        }),
                )
                .child(PixelCropThumb {
                    bytes: Some(test_png(64, 32)),
                    crop: [1, 1, 10, 16],
                    width: 30.,
                    height: 48.,
                })
                .child(match active {
                    SkinsTab::Skins => SkinsTabPanel {
                        account,
                        profile: None,
                        local: AccountSkinSettings::default(),
                        saved_skins: Vec::new(),
                        upload_name,
                        chosen_variant: variant.read().clone(),
                        variant,
                        is_busy: false,
                        busy,
                        status,
                    }
                    .into_element(),
                    SkinsTab::Capes => CapesTabPanel {
                        account,
                        profile: None,
                        local: AccountSkinSettings::default(),
                        saved_capes: Vec::new(),
                        upload_name,
                        is_busy: false,
                        busy,
                        status,
                    }
                    .into_element(),
                })
                .into_element()
        }

        let mut test = launch_test(app);
        for _ in 0..3 {
            test.sync_and_update();
        }
        assert!(test.find(|_, el| {
            Label::try_downcast(el).filter(|l| l.text == "Saved Custom Skins")
        }).is_some());
        let skin_upload_area = test
            .find(|node, el| {
                Label::try_downcast(el)
                    .filter(|l| l.text == "Upload PNG")
                    .map(|_| node.layout().area)
            })
            .expect("Upload PNG button must render");
        assert!(
            skin_upload_area.width() > 40.
                && skin_upload_area.height() >= 14.
                && skin_upload_area.max_x() <= 900.
                && skin_upload_area.max_y() <= 700.,
            "Upload PNG must lie inside viewport, got {skin_upload_area:?}"
        );

        test.click_cursor((25., 20.));
        for _ in 0..3 {
            test.sync_and_update();
        }
        assert!(test.find(|_, el| {
            Label::try_downcast(el)
                .filter(|l| l.text == "Official Minecraft Capes (Free Client-Side)")
        }).is_some());
        let cape_upload_area = test
            .find(|node, el| {
                Label::try_downcast(el)
                    .filter(|l| l.text == "Upload Cape PNG")
                    .map(|_| node.layout().area)
            })
            .expect("Upload Cape PNG button must render");
        assert!(
            cape_upload_area.width() > 40.
                && cape_upload_area.height() >= 14.
                && cape_upload_area.max_x() <= 900.
                && cape_upload_area.max_y() <= 700.,
            "Upload Cape PNG must lie inside viewport without scrolling, got {cape_upload_area:?}"
        );

        test.click_cursor((25., 20.));
        for _ in 0..3 {
            test.sync_and_update();
        }
        assert!(test.find(|_, el| {
            Label::try_downcast(el).filter(|l| l.text == "Saved Custom Skins")
        }).is_some());
    }

    #[test]
    fn saved_skin_card_and_status_banner_render_cleanly() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let _guard = rt.enter();

        fn app() -> Element {
            let upload_name = use_state(String::new);
            let variant = use_state(|| SkinVariant::Classic);
            let busy = use_state(|| false);
            let status = use_state(|| {
                Some(StatusBanner::Success(
                    "Uploaded and equipped custom skin (client-side).".to_string(),
                ))
            });
            let account = CosmeticAccount {
                id: uuid::Uuid::nil(),
                uid: uuid::Uuid::nil().hyphenated().to_string(),
                is_microsoft: true,
            };
            let entry = SavedSkinEntry {
                id: "skin-1".to_string(),
                name: "Uploaded Skin".to_string(),
                file_name: "skin-1.png".to_string(),
                variant: SkinVariant::Classic,
                created_at: 1,
            };
            let local = AccountSkinSettings {
                client_skin: Some(ClientSkinChoice {
                    id: Some("skin-1".to_string()),
                    name: "Uploaded Skin".to_string(),
                    file_name: "skin-1.png".to_string(),
                    variant: SkinVariant::Classic,
                }),
                client_cape: None,
            };

            rect()
                .vertical()
                .width(Size::px(900.))
                .height(Size::px(700.))
                .maybe_child(status.read().as_ref().map(status_banner))
                .child(
                    SkinsTabPanel {
                        account,
                        profile: None,
                        local,
                        saved_skins: vec![entry],
                        upload_name,
                        chosen_variant: variant.read().clone(),
                        variant,
                        is_busy: false,
                        busy,
                        status,
                    }
                    .into_element(),
                )
                .into_element()
        }

        let mut test = launch_test(app);
        for _ in 0..5 {
            test.sync_and_update();
        }
        assert!(test.find(|_, el| {
            Label::try_downcast(el).filter(|l| l.text == "Uploaded Skin")
        }).is_some());
        assert!(test.find(|_, el| {
            Label::try_downcast(el).filter(|l| l.text == "Equipped (Client)")
        }).is_some());
    }
}
