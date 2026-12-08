use std::path::PathBuf;

use bytes::Bytes;
use freya::elements::image::{ImageHandle, image};
use freya::engine::prelude::{Paint, SkData, SkImage, SkRect, raster_n32_premul};
use freya::prelude::*;
use oneclient_auth::{AccountKind, MinecraftAccount};
use oneclient_core::settings::ViewLayout;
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
    Button, Dropdown, FilterMenu, FilterOption, Icon, IconType, OverlayPopup, PlayerModel,
    ScrollArea, Segment, SegmentedControl, TabBar, TabItem, TextInput, open_folder_button,
    popup_surface, use_popup_intro,
};
use crate::hooks::{
    SetDefaultAccountKeys, invalidate_player_cosmetics_queries, loaded_image, settled_or_loading,
    try_accounts, try_default_account, use_account_full_profile, use_accounts, use_cached_image,
    use_current_account, use_local_account_cosmetics, use_set_default_account, use_skins_library,
    use_view_state,
};
use crate::i18n::{t, tf};
use crate::layout::SearchItem;
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};
use crate::ui::{
    border_all_color, centered_note, fixed_grid, grid_columns_for_width, window_logical_size,
};

const PAGE_PADDING: Gaps = Gaps::new(12., 28., 28., 28.);
const COLUMN_GAP_PX: f32 = 24.;
const CARD_GAP_PX: f32 = 12.;
const ROW_GAP_PX: f32 = 8.;
const CARD_HEIGHT_PX: f32 = 192.;
const ROW_HEIGHT_PX: f32 = 64.;
const MAX_CARD_WIDTH_PX: f32 = 280.;
const MAX_ROW_WIDTH_PX: f32 = 520.;
const SIDEBAR_WIDTH_PX: f32 = 360.;
const COMPACT_SIDEBAR_WIDTH_PX: f32 = 300.;
const COMPACT_BELOW_PX: f32 = 1000.;
const INLINE_SEARCH_MIN_PX: f32 = 680.;
const SEARCH_WIDTH_PX: f32 = 220.;
const TOOLBAR_HEIGHT_PX: f32 = 44.;
const PREVIEW_MAX_HEIGHT_PX: f32 = 280.;
const PREVIEW_MIN_SIDEBAR_PX: f32 = 440.;

const PREVIEW_YAW_FRONT: f32 = 0.45;
const PREVIEW_YAW_BACK: f32 = 2.72;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SkinsTab {
    All,
    Skins,
    Capes,
}

impl SkinsTab {
    const ALL: [SkinsTab; 3] = [SkinsTab::All, SkinsTab::Skins, SkinsTab::Capes];

    fn label(self) -> &'static str {
        match self {
            Self::All => t("oneclient.skins.tabs.all"),
            Self::Skins => t("oneclient.skins.tabs.skins"),
            Self::Capes => t("oneclient.skins.tabs.capes"),
        }
    }

    fn shows_skins(self) -> bool {
        matches!(self, Self::All | Self::Skins)
    }

    fn shows_capes(self) -> bool {
        matches!(self, Self::All | Self::Capes)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SourceFilter {
    All,
    Mojang,
    Uploaded,
    Official,
}

impl SourceFilter {
    const ALL: [SourceFilter; 4] = [
        SourceFilter::All,
        SourceFilter::Mojang,
        SourceFilter::Uploaded,
        SourceFilter::Official,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::All => t("oneclient.skins.filter.source.all"),
            Self::Mojang => t("oneclient.skins.filter.source.mojang"),
            Self::Uploaded => t("oneclient.skins.filter.source.uploaded"),
            Self::Official => t("oneclient.skins.filter.source.official"),
        }
    }

    fn matches(self, kind: Self) -> bool {
        self == Self::All || self == kind
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VariantFilter {
    All,
    Classic,
    Slim,
}

impl VariantFilter {
    const ALL: [VariantFilter; 3] = [
        VariantFilter::All,
        VariantFilter::Classic,
        VariantFilter::Slim,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::All => t("oneclient.skins.filter.model.all"),
            Self::Classic => t("oneclient.skins.model.classic"),
            Self::Slim => t("oneclient.skins.model.slim"),
        }
    }

    fn matches(self, variant: &SkinVariant) -> bool {
        match (self, variant) {
            (Self::All, _) => true,
            (Self::Classic, SkinVariant::Classic) => true,
            (Self::Slim, SkinVariant::Slim) => true,
            _ => false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum UploadKind {
    Skin,
    Cape,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ArmStyle {
    Classic,
    Slim,
}

impl ArmStyle {
    fn into_variant(self) -> SkinVariant {
        match self {
            Self::Classic => SkinVariant::Classic,
            Self::Slim => SkinVariant::Slim,
        }
    }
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

        let mut tab = use_state(|| SkinsTab::All);
        let mut yaw = use_state(|| PREVIEW_YAW_FRONT);
        let query = use_state(String::new);
        let mut source_filter = use_state(|| SourceFilter::All);
        let mut variant_filter = use_state(|| VariantFilter::All);
        let layout = use_view_state("skins").layout;
        let show_upload = use_state(|| None::<UploadKind>);
        let upload_name = use_state(String::new);
        let arm_style = use_state(|| ArmStyle::Classic);
        let busy = use_state(|| false);
        let status = use_state(|| None::<StatusBanner>);
        let mut body_width =
            use_state(|| window_logical_size().width - PAGE_PADDING.left() - PAGE_PADDING.right());

        let active_account = try_default_account(&current_query);
        let accounts = try_accounts(&accounts_query).unwrap_or_default();

        let (uuid_str, is_live_microsoft) = match &active_account {
            Some(acc) => (
                acc.id.hyphenated().to_string(),
                acc.kind == AccountKind::Microsoft && !acc.needs_sign_in(),
            ),
            None => (String::new(), false),
        };

        // Keep query hooks unconditional across first-frame account loading.
        let profile_query = use_account_full_profile(uuid_str.clone(), is_live_microsoft);
        let local_query = use_local_account_cosmetics(uuid_str);
        let library_query = use_skins_library();

        let Some(account) = active_account else {
            return rect()
                .width(Size::fill())
                .height(Size::fill())
                .center()
                .child(centered_note(
                    t("oneclient.skins.no_account"),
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
        let active_source = *source_filter.read();
        let active_variant = *variant_filter.read();
        let needle = query.read().trim().to_lowercase();
        let cosmetic_account = CosmeticAccount::from_account(&account);

        let body_w = *body_width.read();
        let sidebar_w = if body_w < COMPACT_BELOW_PX {
            COMPACT_SIDEBAR_WIDTH_PX
        } else {
            SIDEBAR_WIDTH_PX
        };
        let main_w = (body_w - sidebar_w - COLUMN_GAP_PX).max(260.);
        let grid = *layout.read() == ViewLayout::Grid;
        let (columns, item_height, gap) = if grid {
            (
                grid_columns_for_width(main_w, MAX_CARD_WIDTH_PX, CARD_GAP_PX),
                CARD_HEIGHT_PX,
                CARD_GAP_PX,
            )
        } else {
            (
                grid_columns_for_width(main_w, MAX_ROW_WIDTH_PX, ROW_GAP_PX),
                ROW_HEIGHT_PX,
                ROW_GAP_PX,
            )
        };
        let inline_search = main_w >= INLINE_SEARCH_MIN_PX;

        let tabs = SkinsTab::ALL.map(|value| {
            TabItem::new(value.label(), active_tab == value).on_press(move |_| {
                tab.set(value);
                match value {
                    SkinsTab::Skins | SkinsTab::All => yaw.set(PREVIEW_YAW_FRONT),
                    SkinsTab::Capes => yaw.set(PREVIEW_YAW_BACK),
                }
            })
        });

        let filters = rect()
            .horizontal()
            .spacing(8.)
            .child(
                FilterMenu::new(
                    active_source != SourceFilter::All || active_variant != VariantFilter::All,
                )
                .section(
                    t("oneclient.skins.filter.source"),
                    SourceFilter::ALL.map(|opt| {
                        FilterOption::new(opt.label(), active_source == opt, move |()| {
                            source_filter.set(opt);
                        })
                    }),
                )
                .section(
                    t("oneclient.skins.filter.model"),
                    VariantFilter::ALL.map(|opt| {
                        FilterOption::new(opt.label(), active_variant == opt, move |()| {
                            variant_filter.set(opt);
                        })
                    }),
                ),
            )
            .child(layout_toggle(layout))
            .into_element();

        let catalog = build_catalog_sections(
            &cosmetic_account,
            profile_view.as_ref(),
            &local_cosmetics.settings,
            &library.saved_skins,
            &library.saved_capes,
            active_tab,
            active_source,
            active_variant,
            &needle,
            grid,
            columns,
            item_height,
            gap,
            is_busy,
            busy,
            status,
            show_upload,
        );

        let upload_modal = (*show_upload.read()).map(|kind| {
            UploadCosmeticModal {
                kind,
                uid: cosmetic_account.uid.clone(),
                upload_name,
                arm_style,
                is_busy,
                busy,
                status,
                show_upload,
            }
            .into_element()
        });

        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .overflow(Overflow::Clip)
            .padding(PAGE_PADDING)
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .height(Size::fill())
                    .content(Content::Flex)
                    .spacing(COLUMN_GAP_PX)
                    .on_sized(move |event: Event<SizedEventData>| {
                        let width = event.data().area.width();
                        if (width - *body_width.peek()).abs() > 0.5 {
                            *body_width.write() = width;
                        }
                    })
                    .child(
                        rect()
                            .vertical()
                            .width(Size::flex(1.0))
                            .height(Size::fill())
                            .content(Content::Flex)
                            .spacing(18.)
                            .child(page_header(active_tab, is_busy, show_upload))
                            .child(toolbar(tabs, query, inline_search.then(|| filters.clone())))
                            .maybe_child((!inline_search).then(|| {
                                rect()
                                    .horizontal()
                                    .width(Size::fill())
                                    .content(Content::Flex)
                                    .spacing(8.)
                                    .child(search_input(query, Size::flex(1.)))
                                    .child(filters)
                                    .into_element()
                            }))
                            .maybe_child(status_val.as_ref().map(|b| status_banner(b, status)))
                            .child(
                                ScrollArea::new()
                                    .width(Size::fill())
                                    .height(Size::flex(1.0))
                                    .scrollbar_gutter(true)
                                    .spacing(22.)
                                    .children(catalog),
                            ),
                    )
                    .child(preview_sidebar(
                        sidebar_w,
                        account,
                        accounts,
                        set_default,
                        active_yaw,
                        &local_cosmetics.settings,
                        profile_view.as_ref(),
                        is_busy,
                        yaw,
                        busy,
                        status,
                        show_upload,
                    )),
            )
            .maybe_child(upload_modal)
            .into_element()
    }
}

#[allow(clippy::too_many_arguments)]
fn build_catalog_sections(
    account: &CosmeticAccount,
    profile: Option<&PlayerProfileView>,
    local: &AccountSkinSettings,
    saved_skins: &[SavedSkinEntry],
    saved_capes: &[SavedCapeEntry],
    tab: SkinsTab,
    source_filter: SourceFilter,
    variant_filter: VariantFilter,
    needle: &str,
    grid: bool,
    columns: usize,
    item_height: f32,
    gap: f32,
    is_busy: bool,
    busy: State<bool>,
    status: State<Option<StatusBanner>>,
    mut show_upload: State<Option<UploadKind>>,
) -> Vec<Element> {
    let mut sections: Vec<Element> = Vec::new();
    let is_microsoft = account.is_microsoft;
    let active_client_skin_id = local.client_skin.as_ref().and_then(|s| s.id.as_deref());

    if tab.shows_skins() {
        if source_filter.matches(SourceFilter::Mojang)
            && let Some(p) = profile
            && is_microsoft
            && !p.skins.is_empty()
        {
            let cards: Vec<Element> = p
                .skins
                .iter()
                .filter(|s| {
                    variant_filter.matches(&s.variant)
                        && matches_needle(
                            &format!("mojang {}", variant_label(&s.variant)),
                            needle,
                        )
                })
                .map(|s| {
                    MojangSkinItem {
                        key: DiffKey::from(&s.id),
                        account: account.clone(),
                        skin: s.clone(),
                        mojang_is_authoritative: local.client_skin.is_none(),
                        grid,
                        is_busy,
                        busy,
                        status,
                    }
                    .into_element()
                })
                .collect();

            if !cards.is_empty() {
                sections.push(section_block(
                    t("oneclient.skins.section.mojang_skins.title"),
                    t("oneclient.skins.section.mojang_skins.caption"),
                    fixed_grid(cards, columns, item_height, gap),
                ));
            }
        }

        if source_filter.matches(SourceFilter::Uploaded) {
            let cards: Vec<Element> = saved_skins
                .iter()
                .filter(|e| {
                    variant_filter.matches(&e.variant)
                        && matches_needle(
                            &format!("{} {}", e.name, variant_label(&e.variant)),
                            needle,
                        )
                })
                .map(|entry| {
                    let active_client = active_client_skin_id == Some(entry.id.as_str());
                    SavedSkinItem {
                        key: DiffKey::from(&entry.id),
                        account: account.clone(),
                        entry: entry.clone(),
                        is_microsoft,
                        active_client,
                        grid,
                        is_busy,
                        busy,
                        status,
                    }
                    .into_element()
                })
                .collect();

            if !cards.is_empty() {
                sections.push(section_block(
                    t("oneclient.skins.section.uploaded_skins.title"),
                    t("oneclient.skins.section.uploaded_skins.caption"),
                    fixed_grid(cards, columns, item_height, gap),
                ));
            } else if needle.is_empty()
                && source_filter == SourceFilter::All
                && variant_filter == VariantFilter::All
            {
                sections.push(section_block(
                    t("oneclient.skins.section.uploaded_skins.title"),
                    t("oneclient.skins.section.uploaded_skins.empty_caption"),
                    empty_upload_prompt(
                        t("oneclient.skins.section.uploaded_skins.empty_body"),
                        t("oneclient.skins.action.upload_skin"),
                        is_busy,
                        move |_| show_upload.set(Some(UploadKind::Skin)),
                    ),
                ));
            }
        }
    }

    if tab.shows_capes() {
        if source_filter.matches(SourceFilter::Uploaded) && !saved_capes.is_empty() {
            let cards: Vec<Element> = saved_capes
                .iter()
                .filter(|e| matches_needle(&e.name, needle))
                .map(|entry| {
                    let active = local
                        .client_cape
                        .as_ref()
                        .is_some_and(|c| c.kind == ClientCapeKind::Custom && c.id == entry.id);
                    CustomCapeItem {
                        key: DiffKey::from(&entry.id),
                        uid: account.uid.clone(),
                        entry: entry.clone(),
                        active,
                        grid,
                        is_busy,
                        busy,
                        status,
                    }
                    .into_element()
                })
                .collect();

            if !cards.is_empty() {
                sections.push(section_block(
                    t("oneclient.skins.section.uploaded_capes.title"),
                    t("oneclient.skins.section.uploaded_capes.caption"),
                    fixed_grid(cards, columns, item_height, gap),
                ));
            }
        }

        if source_filter.matches(SourceFilter::Mojang)
            && let Some(p) = profile
            && is_microsoft
            && !p.capes.is_empty()
        {
            let cards: Vec<Element> = p
                .capes
                .iter()
                .filter(|c| matches_needle(&c.alias, needle))
                .map(|cape| {
                    OwnedMojangCapeItem {
                        key: DiffKey::from(&cape.id),
                        account: account.clone(),
                        cape: cape.clone(),
                        mojang_is_authoritative: local.client_cape.is_none(),
                        grid,
                        is_busy,
                        busy,
                        status,
                    }
                    .into_element()
                })
                .collect();

            if !cards.is_empty() {
                sections.push(section_block(
                    t("oneclient.skins.section.mojang_capes.title"),
                    t("oneclient.skins.section.mojang_capes.caption"),
                    fixed_grid(cards, columns, item_height, gap),
                ));
            }
        }

        if source_filter.matches(SourceFilter::Official) {
            let cards: Vec<Element> = OFFICIAL_CAPES
                .iter()
                .filter(|preset| {
                    matches_needle(&format!("{} {}", preset.name, preset.year_note), needle)
                })
                .map(|preset| {
                    let active = local.client_cape.as_ref().is_some_and(|c| {
                        c.kind == ClientCapeKind::OfficialPreset && c.id == preset.id
                    });
                    OfficialCapeItem {
                        key: DiffKey::from(&preset.id),
                        uid: account.uid.clone(),
                        preset,
                        active,
                        grid,
                        is_busy,
                        busy,
                        status,
                    }
                    .into_element()
                })
                .collect();

            if !cards.is_empty() {
                sections.push(section_block(
                    t("oneclient.skins.section.official_capes.title"),
                    t("oneclient.skins.section.official_capes.caption"),
                    fixed_grid(cards, columns, item_height, gap),
                ));
            }
        }
    }

    if sections.is_empty() {
        sections.push(
            label()
                .text(t("oneclient.skins.empty_filter"))
                .font_size(text_size(13.))
                .color(colors::fg_secondary())
                .into_element(),
        );
    }

    sections
}

fn page_header(
    active_tab: SkinsTab,
    is_busy: bool,
    mut show_upload: State<Option<UploadKind>>,
) -> impl IntoElement {
    let (btn_label, upload_kind) = match active_tab {
        SkinsTab::Capes => (t("oneclient.skins.action.upload_cape"), UploadKind::Cape),
        SkinsTab::All | SkinsTab::Skins => (t("oneclient.skins.action.upload_skin"), UploadKind::Skin),
    };

    rect()
        .horizontal()
        .width(Size::fill())
        .cross_align(Alignment::End)
        .content(Content::Flex)
        .spacing(16.)
        .child(
            rect()
                .vertical()
                .width(Size::flex(1.))
                .spacing(6.)
                .child(
                    label()
                        .text(t("oneclient.wardrobe.title"))
                        .font_size(text_size(32.))
                        .font_weight(FontWeight::SEMI_BOLD)
                        .color(colors::fg_strong()),
                )
                .child(
                    label()
                        .text(t("oneclient.skins.subtitle"))
                        .font_size(text_size(13.))
                        .color(colors::fg_secondary()),
                ),
        )
        .child(
            rect()
                .horizontal()
                .spacing(8.)
                .maybe_child((active_tab == SkinsTab::All).then(|| {
                    Button::new()
                        .secondary()
                        .disabled(is_busy)
                        .on_press(move |_| show_upload.set(Some(UploadKind::Cape)))
                        .child(Icon::new(IconType::Plus).size(15.))
                        .text(t("oneclient.skins.action.upload_cape"))
                        .into_element()
                }))
                .child(
                    Button::new()
                        .primary()
                        .disabled(is_busy)
                        .on_press(move |_| show_upload.set(Some(upload_kind)))
                        .child(Icon::new(IconType::Plus).size(16.))
                        .text(btn_label),
                ),
        )
}

fn bottom_border() -> Border {
    Border::new()
        .fill(colors::component_border())
        .width(BorderWidth {
            top: 0.,
            right: 0.,
            bottom: 1.,
            left: 0.,
        })
}

fn toolbar(
    tabs: impl IntoIterator<Item = TabItem>,
    query: State<String>,
    inline_filters: Option<Element>,
) -> impl IntoElement {
    rect()
        .horizontal()
        .width(Size::fill())
        .height(Size::px(TOOLBAR_HEIGHT_PX))
        .cross_align(Alignment::Center)
        .content(Content::Flex)
        .border(bottom_border())
        .child(
            TabBar::new()
                .width(Size::auto())
                .height(Size::fill())
                .spacing(24.)
                .font_size(text_size(14.))
                .tabs(tabs),
        )
        .child(rect().width(Size::flex(1.0)))
        .maybe_child(inline_filters.map(|filters| {
            rect()
                .horizontal()
                .spacing(8.)
                .child(search_input(query, Size::px(SEARCH_WIDTH_PX)))
                .child(filters)
                .into_element()
        }))
}

fn layout_toggle(layout: State<ViewLayout>) -> Element {
    SegmentedControl::new(layout)
        .height(34.)
        .icon_size(15.)
        .equal_width(34.)
        .segment(Segment::new(ViewLayout::List).icon(IconType::ParagraphWrap))
        .segment(Segment::new(ViewLayout::Grid).icon(IconType::DotsGrid))
        .into_element()
}

fn search_input(query: State<String>, width: Size) -> Element {
    TextInput::new(query)
        .search()
        .clearable()
        .width(width)
        .height(Size::px(34.))
        .placeholder(t("oneclient.skins.search.placeholder"))
        .leading(
            Icon::new(IconType::SearchMd)
                .size(14.)
                .color(colors::fg_secondary())
                .into_element(),
        )
        .into_element()
}

fn section_block(title: &str, caption: &str, content: Element) -> Element {
    rect()
        .vertical()
        .width(Size::fill())
        .spacing(10.)
        .child(
            rect()
                .horizontal()
                .cross_align(Alignment::Center)
                .spacing(10.)
                .child(
                    label()
                        .text(title.to_string())
                        .font_size(text_size(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .color(colors::fg_primary()),
                )
                .child(
                    label()
                        .text(caption.to_string())
                        .font_size(text_size(12.))
                        .color(colors::fg_secondary()),
                ),
        )
        .child(content)
        .into_element()
}

fn empty_upload_prompt(
    message: &str,
    button_text: &str,
    disabled: bool,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .main_align(Alignment::SpaceBetween)
        .spacing(16.)
        .padding(Gaps::new_symmetric(16., 18.))
        .corner_radius(rounded(12.))
        .background(colors::component_bg())
        .border(border_all_color(1., colors::component_border()))
        .child(
            label()
                .text(message.to_string())
                .font_size(text_size(12.))
                .max_lines(2)
                .width(Size::flex(1.0))
                .color(colors::fg_secondary()),
        )
        .child(
            Button::new()
                .secondary()
                .small()
                .disabled(disabled)
                .child(Icon::new(IconType::Plus).size(14.))
                .text(button_text.to_string())
                .on_press(on_press),
        )
        .into_element()
}

fn status_banner(banner: &StatusBanner, mut status: State<Option<StatusBanner>>) -> Element {
    let (msg, icon, color) = match banner {
        StatusBanner::Success(msg) => (msg, IconType::CheckCircle, colors::brand()),
        StatusBanner::Error(msg) => (msg, IconType::AlertCircle, colors::danger()),
    };

    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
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
                .width(Size::flex(1.0))
                .color(colors::fg_primary()),
        )
        .child(
            Button::new()
                .ghost()
                .icon()
                .small()
                .on_press(move |_| status.set(None))
                .child(Icon::new(IconType::XClose).size(14.).color(colors::fg_muted())),
        )
        .into_element()
}

#[allow(clippy::too_many_arguments)]
fn preview_sidebar(
    width: f32,
    account: MinecraftAccount,
    accounts: Vec<MinecraftAccount>,
    set_default: crate::hooks::UseSetDefaultAccount,
    yaw: f32,
    local: &AccountSkinSettings,
    profile: Option<&PlayerProfileView>,
    busy_val: bool,
    yaw_state: State<f32>,
    busy: State<bool>,
    status: State<Option<StatusBanner>>,
    mut show_upload: State<Option<UploadKind>>,
) -> Element {
    let uuid = account.id.hyphenated().to_string();
    let skin_label = if let Some(cs) = &local.client_skin {
        format!("{} ({})", cs.name, variant_label(&cs.variant))
    } else if let Some(p) = profile {
        let model = if p.is_slim {
            t("oneclient.skins.model.slim")
        } else {
            t("oneclient.skins.model.classic")
        };
        tf("oneclient.skins.sidebar.skin_mojang", &[&model])
    } else {
        t("oneclient.skins.sidebar.default_skin").to_string()
    };

    let cape_label = if let Some(cc) = &local.client_cape {
        tf("oneclient.skins.sidebar.cape_client", &[&cc.name])
    } else if let Some(active) = profile.and_then(|p| p.capes.iter().find(|c| c.state == "ACTIVE")) {
        tf("oneclient.skins.sidebar.cape_mojang", &[&active.alias])
    } else {
        t("oneclient.skins.sidebar.none").to_string()
    };

    let mode_label = match account.kind {
        AccountKind::Microsoft if !account.needs_sign_in() => t("oneclient.skins.sidebar.mode.microsoft"),
        AccountKind::Microsoft => t("oneclient.skins.sidebar.mode.reauth"),
        AccountKind::Offline => t("oneclient.skins.sidebar.mode.offline"),
    };

    let has_client_skin = local.client_skin.is_some();
    let has_client_cape = local.client_cape.is_some();
    let has_mojang_cape = profile.is_some_and(|p| p.capes.iter().any(|c| c.state == "ACTIVE"));
    let is_back = (yaw - PREVIEW_YAW_BACK).abs() < 1.0;

    let account_picker = (accounts.len() > 1).then(|| {
        let others: Vec<MinecraftAccount> = accounts
            .into_iter()
            .filter(|a| a.id != account.id)
            .collect();
        let options: Vec<String> = others
            .iter()
            .map(|a| format!("{} ({})", a.username, short_kind_label(a)))
            .collect();
        let ids: Vec<uuid::Uuid> = others.iter().map(|a| a.id).collect();
        rect()
            .vertical()
            .width(Size::fill())
            .spacing(6.)
            .child(
                label()
                    .text(t("oneclient.skins.sidebar.active_account"))
                    .font_size(text_size(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .color(colors::fg_secondary()),
            )
            .child(
                Dropdown::new(
                    format!("{} ({})", account.username, short_kind_label(&account)),
                    options,
                )
                .outlined()
                .width(Size::fill())
                .height(Size::px(38.))
                .on_select(move |idx: usize| {
                    if let Some(id) = ids.get(idx).copied() {
                        set_default.mutate(SetDefaultAccountKeys { id: Some(id) });
                    }
                }),
            )
            .into_element()
    });

    let skins_dir = oneclient_common::paths::data_dir()
        .ok()
        .map(|d| d.join("skins_capes"));

    let meta = [
        (t("oneclient.skins.sidebar.active_skin"), skin_label),
        (t("oneclient.skins.sidebar.active_cape"), cape_label),
        (t("oneclient.skins.sidebar.sync_mode"), mode_label.to_string()),
    ];

    let uuid_clear_skin = uuid.clone();
    let account_clear_cape = account.clone();

    rect()
        .width(Size::px(width))
        .min_width(Size::px(width))
        .height(Size::fill())
        .vertical()
        .content(Content::Flex)
        .corner_radius(rounded(20.))
        .background(colors::page_elevated())
        .border(border_all_color(1., colors::component_border()))
        .overflow(Overflow::Clip)
        .child(preview_stage(
            &uuid,
            yaw,
            is_back,
            &account,
            yaw_state,
            PREVIEW_MAX_HEIGHT_PX,
        ))
        .child(
            rect()
                .vertical()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .content(Content::Flex)
                .padding(Gaps::new(8., 22., 22., 22.))
                .spacing(16.)
                .child(
                    ScrollArea::new()
                        .width(Size::fill())
                        .height(Size::flex(1.0))
                        .scrollbar_gutter(true)
                        .spacing(16.)
                        .child(
                            rect()
                                .vertical()
                                .width(Size::fill())
                                .spacing(4.)
                                .child(
                                    label()
                                        .text(account.username.clone())
                                        .font_size(text_size(24.))
                                        .font_weight(FontWeight::SEMI_BOLD)
                                        .color(colors::fg_strong()),
                                )
                                .child(
                                    label()
                                        .text(mode_label)
                                        .font_size(text_size(13.))
                                        .color(colors::fg_secondary()),
                                ),
                        )
                        .append_children(account_picker)
                        .child(meta_list(&meta)),
                )
                .child(
                    rect()
                        .vertical()
                        .width(Size::fill())
                        .spacing(8.)
                        .maybe_child((has_client_skin || has_client_cape || has_mojang_cape).then(|| {
                            rect()
                                .horizontal()
                                .width(Size::fill())
                                .content(Content::Flex)
                                .spacing(8.)
                                .maybe_child(has_client_skin.then(|| {
                                    let u = uuid_clear_skin.clone();
                                    Button::new()
                                        .secondary()
                                        .small()
                                        .width(Size::flex(1.0))
                                        .disabled(busy_val)
                                        .text(t("oneclient.skins.action.reset_skin"))
                                        .on_press(move |_| {
                                            let u = u.clone();
                                            run_cosmetic_task(
                                                busy,
                                                status,
                                                t("oneclient.skins.status.reverted_skin"),
                                                async move {
                                                    set_account_client_skin(&u, None).await?;
                                                    Ok(())
                                                },
                                            );
                                        })
                                        .into_element()
                                }))
                                .maybe_child((has_client_cape || has_mojang_cape).then(|| {
                                    let acc = account_clear_cape.clone();
                                    let clears_client = has_client_cape;
                                    Button::new()
                                        .secondary()
                                        .small()
                                        .width(Size::flex(1.0))
                                        .disabled(busy_val)
                                        .text(if clears_client {
                                            t("oneclient.skins.action.remove_cape")
                                        } else {
                                            t("oneclient.skins.action.hide_cape")
                                        })
                                        .on_press(move |_| {
                                            let acc = acc.clone();
                                            let uid = acc.id.hyphenated().to_string();
                                            run_cosmetic_task(
                                                busy,
                                                status,
                                                t("oneclient.skins.status.removed_cape"),
                                                async move {
                                                    if clears_client {
                                                        clear_account_client_cape(&uid).await?;
                                                    } else {
                                                        let state = crate::launcher::state()?;
                                                        let authed =
                                                            state.auth.account_for_launch(acc.id).await?;
                                                        let updated = hide_cape(
                                                            &state.services.requester,
                                                            &authed.access_token,
                                                        )
                                                        .await?;
                                                        store_profile_view(&uid, updated).await;
                                                    }
                                                    Ok(())
                                                },
                                            );
                                        })
                                        .into_element()
                                }))
                                .into_element()
                        }))
                        .child(
                            rect()
                                .horizontal()
                                .width(Size::fill())
                                .content(Content::Flex)
                                .spacing(8.)
                                .child(
                                    Button::new()
                                        .primary()
                                        .width(Size::flex(1.0))
                                        .disabled(busy_val)
                                        .child(Icon::new(IconType::Plus).size(15.))
                                        .text(if is_back {
                                            t("oneclient.skins.action.upload_cape")
                                        } else {
                                            t("oneclient.skins.action.upload_skin")
                                        })
                                        .on_press(move |_| {
                                            show_upload.set(Some(if is_back {
                                                UploadKind::Cape
                                            } else {
                                                UploadKind::Skin
                                            }));
                                        }),
                                )
                                .maybe_child(skins_dir.map(open_folder_button)),
                        ),
                ),
        )
        .into_element()
}

fn preview_stage(
    uuid: &str,
    yaw: f32,
    is_back: bool,
    account: &MinecraftAccount,
    mut yaw_state: State<f32>,
    height: f32,
) -> Element {
    let badge_text = match account.kind {
        AccountKind::Microsoft if !account.needs_sign_in() => t("oneclient.skins.sidebar.badge.microsoft"),
        AccountKind::Microsoft => t("oneclient.skins.sidebar.badge.reauth"),
        AccountKind::Offline => t("oneclient.skins.sidebar.badge.offline"),
    };

    rect()
        .width(Size::fill())
        .height(Size::px(height))
        .min_height(Size::px(PREVIEW_MIN_SIDEBAR_PX * 0.45))
        .background(colors::page())
        .child(
            rect()
                .width(Size::fill())
                .height(Size::fill())
                .position(Position::new_absolute())
                .child(
                    PlayerModel::new(uuid.to_string())
                        .width(Size::fill())
                        .height(Size::fill())
                        .yaw(yaw)
                        .zoom(1.12),
                ),
        )
        .child(
            rect()
                .width(Size::fill())
                .height(Size::fill())
                .position(Position::new_absolute())
                .layer(Layer::Relative(2))
                .background(
                    LinearGradient::new()
                        .angle(0.)
                        .stop((colors::page_elevated().with_a(0), 68.))
                        .stop((colors::page_elevated().with_a(235), 100.)),
                ),
        )
        .child(
            rect()
                .position(Position::new_absolute().top(14.).left(14.))
                .layer(Layer::Relative(4))
                .padding(Gaps::new_symmetric(5., 10.))
                .corner_radius(rounded(8.))
                .background(Color::from_af32rgb(0.66, 11, 16, 19))
                .child(
                    label()
                        .text(badge_text)
                        .font_size(text_size(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .color(colors::on_media()),
                ),
        )
        .child(
            rect()
                .position(Position::new_absolute().top(12.).right(12.))
                .layer(Layer::Relative(4))
                .horizontal()
                .spacing(4.)
                .padding(Gaps::new_all(3.))
                .corner_radius(rounded(8.))
                .background(Color::from_af32rgb(0.66, 11, 16, 19))
                .child(camera_chip(t("oneclient.skins.sidebar.camera.front"), !is_back, move |_| {
                    yaw_state.set(PREVIEW_YAW_FRONT);
                }))
                .child(camera_chip(t("oneclient.skins.sidebar.camera.back"), is_back, move |_| {
                    yaw_state.set(PREVIEW_YAW_BACK);
                })),
        )
        .into_element()
}

fn camera_chip(
    text: &'static str,
    active: bool,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Element {
    rect()
        .padding(Gaps::new_symmetric(4., 8.))
        .corner_radius(rounded(6.))
        .background(if active {
            colors::brand_surface()
        } else {
            Color::TRANSPARENT
        })
        .cursor(CursorIcon::Pointer)
        .on_press(on_press)
        .child(
            label()
                .text(text)
                .font_size(text_size(11.))
                .font_weight(if active {
                    FontWeight::SEMI_BOLD
                } else {
                    FontWeight::NORMAL
                })
                .color(if active {
                    colors::brand_light()
                } else {
                    colors::on_media()
                }),
        )
        .into_element()
}

fn meta_list(meta: &[(&'static str, String)]) -> Element {
    rect()
        .vertical()
        .width(Size::fill())
        .children(meta.iter().map(|(key, value)| {
            rect()
                .horizontal()
                .width(Size::fill())
                .main_align(Alignment::SpaceBetween)
                .spacing(12.)
                .padding(Gaps::new_symmetric(9., 0.))
                .border(bottom_border())
                .child(
                    label()
                        .text(key.to_string())
                        .font_size(text_size(13.))
                        .color(colors::fg_secondary()),
                )
                .child(
                    label()
                        .text(value.clone())
                        .font_size(text_size(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .max_lines(1)
                        .text_overflow(TextOverflow::Ellipsis)
                        .color(colors::fg_primary()),
                )
                .into_element()
        }))
        .into_element()
}

#[derive(PartialEq)]
struct UploadCosmeticModal {
    kind: UploadKind,
    uid: String,
    upload_name: State<String>,
    arm_style: State<ArmStyle>,
    is_busy: bool,
    busy: State<bool>,
    status: State<Option<StatusBanner>>,
    show_upload: State<Option<UploadKind>>,
}

impl Component for UploadCosmeticModal {
    fn render(&self) -> impl IntoElement {
        let mut show_upload = self.show_upload;
        let kind = self.kind;
        let uid = self.uid.clone();
        let name_input = self.upload_name;
        let arm_state = self.arm_style;
        let chosen_variant = arm_state.read().into_variant();
        let busy = self.busy;
        let status = self.status;
        let alive = use_hook(try_consume_context::<AliveGuard>);
        let is_busy = self.is_busy;
        let intro = use_popup_intro();

        let (title, hint, btn_text) = match kind {
            UploadKind::Skin => (
                t("oneclient.skins.modal.skin.title"),
                t("oneclient.skins.modal.skin.hint"),
                t("oneclient.skins.modal.skin.choose"),
            ),
            UploadKind::Cape => (
                t("oneclient.skins.modal.cape.title"),
                t("oneclient.skins.modal.cape.hint"),
                t("oneclient.skins.modal.cape.choose"),
            ),
        };

        OverlayPopup::new()
            .on_close(move |_| show_upload.set(None))
            .child(
                rect()
                    .width(Size::window_percent(100.))
                    .height(Size::window_percent(100.))
                    .center()
                    .child(
                        popup_surface(intro)
                            .width(Size::px(460.))
                            .max_width(Size::window_percent(92.))
                            .padding(Gaps::new_all(22.))
                            .spacing(16.)
                            .child(
                                rect()
                                    .horizontal()
                                    .width(Size::fill())
                                    .cross_align(Alignment::Center)
                                    .main_align(Alignment::SpaceBetween)
                                    .child(
                                        label()
                                            .text(title)
                                            .font_size(text_size(18.))
                                            .font_weight(FontWeight::SEMI_BOLD)
                                            .color(colors::fg_strong()),
                                    )
                                    .child(
                                        Button::new()
                                            .ghost()
                                            .icon()
                                            .small()
                                            .on_press(move |_| show_upload.set(None))
                                            .child(
                                                Icon::new(IconType::XClose)
                                                    .size(16.)
                                                    .color(colors::fg_muted()),
                                            ),
                                    ),
                            )
                            .child(
                                rect()
                                    .vertical()
                                    .width(Size::fill())
                                    .spacing(6.)
                                    .child(
                                        label()
                                            .text(t("oneclient.skins.modal.name_label"))
                                            .font_size(text_size(12.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .color(colors::fg_secondary()),
                                    )
                                    .child(
                                        TextInput::new(self.upload_name)
                                            .width(Size::fill())
                                            .height(Size::px(36.))
                                            .placeholder(t("oneclient.skins.modal.name_placeholder")),
                                    ),
                            )
                            .maybe_child((kind == UploadKind::Skin).then(|| {
                                rect()
                                    .vertical()
                                    .width(Size::fill())
                                    .spacing(6.)
                                    .child(
                                        label()
                                            .text(t("oneclient.skins.modal.arm_model"))
                                            .font_size(text_size(12.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .color(colors::fg_secondary()),
                                    )
                                    .child(
                                        SegmentedControl::new(arm_state)
                                            .height(34.)
                                            .segment(
                                                Segment::new(ArmStyle::Classic)
                                                    .label(t("oneclient.skins.model.classic_full")),
                                            )
                                            .segment(
                                                Segment::new(ArmStyle::Slim)
                                                    .label(t("oneclient.skins.model.slim_full")),
                                            ),
                                    )
                                    .into_element()
                            }))
                            .child(
                                label()
                                    .text(hint)
                                    .font_size(text_size(12.))
                                    .max_lines(4)
                                    .color(colors::fg_secondary()),
                            )
                            .child(
                                rect()
                                    .horizontal()
                                    .width(Size::fill())
                                    .main_align(Alignment::End)
                                    .spacing(8.)
                                    .child(
                                        Button::new()
                                            .secondary()
                                            .text(t("oneclient.common.cancel"))
                                            .on_press(move |_| show_upload.set(None)),
                                    )
                                    .child(
                                        Button::new()
                                            .primary()
                                            .disabled(is_busy)
                                            .child(Icon::new(IconType::Plus).size(15.))
                                            .text(btn_text)
                                            .on_press(move |_| {
                                                let draft = name_input.read().clone();
                                                show_upload.set(None);
                                                match kind {
                                                    UploadKind::Skin => pick_and_save_skin(
                                                        draft,
                                                        chosen_variant.clone(),
                                                        uid.clone(),
                                                        busy,
                                                        status,
                                                        name_input,
                                                        alive.clone(),
                                                    ),
                                                    UploadKind::Cape => pick_and_save_cape(
                                                        draft,
                                                        uid.clone(),
                                                        busy,
                                                        status,
                                                        name_input,
                                                        alive.clone(),
                                                    ),
                                                }
                                            }),
                                    ),
                            ),
                    ),
            )
            .into_element()
    }
}

fn cosmetic_item_shell(
    grid: bool,
    title: String,
    subtitle: String,
    source_badge: &'static str,
    active: bool,
    thumb: Option<Bytes>,
    crop: [i32; 4],
    thumb_aspect_cape: bool,
    delete_btn: Option<Element>,
    actions: Vec<Element>,
) -> Element {
    let mut hovering = use_state(|| false);
    let a11y_id = use_a11y();
    let focus = use_focus(a11y_id);
    let hovered = *hovering.read();
    let focused = focus().is_focused();

    let border = if active || focused {
        border_all_color(2., colors::brand())
    } else if hovered {
        border_all_color(1., colors::component_border_hover())
    } else {
        border_all_color(1., colors::component_border())
    };

    if !grid {
        let thumb_w = if thumb_aspect_cape { 26. } else { 40. };
        let thumb_h = 40.;
        return rect()
            .horizontal()
            .width(Size::fill())
            .height(Size::px(ROW_HEIGHT_PX))
            .padding(Gaps::new(0., 12., 0., 12.))
            .spacing(12.)
            .cross_align(Alignment::Center)
            .content(Content::Flex)
            .corner_radius(rounded(12.))
            .background(if active {
                colors::brand().with_a(36)
            } else if hovered {
                colors::component_bg_hover()
            } else {
                colors::component_bg()
            })
            .border(border)
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .on_pointer_enter(move |_| hovering.set(true))
            .on_pointer_leave(move |_| hovering.set(false))
            .child(
                rect()
                    .width(Size::px(40.))
                    .height(Size::px(40.))
                    .center()
                    .child(PixelCropThumb {
                        bytes: thumb,
                        crop,
                        width: thumb_w,
                        height: thumb_h,
                    }),
            )
            .child(
                rect()
                    .vertical()
                    .width(Size::flex(1.0))
                    .min_width(Size::px(0.))
                    .spacing(2.)
                    .child(
                        label()
                            .text(title)
                            .font_size(text_size(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .max_lines(1)
                            .text_overflow(TextOverflow::Ellipsis)
                            .color(colors::fg_primary()),
                    )
                    .child(
                        label()
                            .text(format!("{subtitle} · {source_badge}"))
                            .font_size(text_size(12.))
                            .max_lines(1)
                            .text_overflow(TextOverflow::Ellipsis)
                            .color(if active {
                                colors::brand_light()
                            } else {
                                colors::fg_secondary()
                            }),
                    ),
            )
            .child(
                rect()
                    .horizontal()
                    .cross_align(Alignment::Center)
                    .spacing(6.)
                    .children(actions)
                    .maybe_child(delete_btn),
            )
            .into_element();
    }

    let (tw, th) = if thumb_aspect_cape { (36., 56.) } else { (54., 54.) };
    rect()
        .vertical()
        .width(Size::fill())
        .height(Size::px(CARD_HEIGHT_PX))
        .corner_radius(rounded(16.))
        .overflow(Overflow::Clip)
        .background(if active {
            colors::brand_surface()
        } else {
            colors::page_elevated()
        })
        .border(border)
        .a11y_id(a11y_id)
        .a11y_focusable(true)
        .on_pointer_enter(move |_| hovering.set(true))
        .on_pointer_leave(move |_| hovering.set(false))
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(90.))
                .background(colors::component_bg())
                .center()
                .child(PixelCropThumb {
                    bytes: thumb,
                    crop,
                    width: tw,
                    height: th,
                })
                .child(
                    rect()
                        .position(Position::new_absolute().top(8.).left(8.))
                        .padding(Gaps::new_symmetric(3., 8.))
                        .corner_radius(rounded(999.))
                        .background(if active {
                            colors::brand_surface()
                        } else {
                            Color::from_af32rgb(0.66, 11, 16, 19)
                        })
                        .child(
                            label()
                                .text(source_badge)
                                .font_size(text_size(10.))
                                .font_weight(FontWeight::MEDIUM)
                                .color(if active {
                                    colors::brand_light()
                                } else {
                                    colors::on_media()
                                }),
                        ),
                )
                .maybe_child(delete_btn.map(|btn| {
                    rect()
                        .position(Position::new_absolute().top(6.).right(6.))
                        .child(btn)
                        .into_element()
                })),
        )
        .child(
            rect()
                .vertical()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .padding(Gaps::new_all(12.))
                .main_align(Alignment::SpaceBetween)
                .child(
                    rect()
                        .vertical()
                        .width(Size::fill())
                        .spacing(2.)
                        .child(
                            label()
                                .text(title)
                                .font_size(text_size(14.))
                                .font_weight(FontWeight::SEMI_BOLD)
                                .max_lines(1)
                                .text_overflow(TextOverflow::Ellipsis)
                                .color(colors::fg_primary()),
                        )
                        .child(
                            label()
                                .text(subtitle)
                                .font_size(text_size(12.))
                                .max_lines(1)
                                .text_overflow(TextOverflow::Ellipsis)
                                .color(if active {
                                    colors::brand_light()
                                } else {
                                    colors::fg_secondary()
                                }),
                        ),
                )
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .content(Content::Flex)
                        .spacing(6.)
                        .children(actions),
                ),
        )
        .into_element()
}

#[derive(PartialEq)]
struct MojangSkinItem {
    key: DiffKey,
    account: CosmeticAccount,
    skin: MojangSkin,
    mojang_is_authoritative: bool,
    grid: bool,
    is_busy: bool,
    busy: State<bool>,
    status: State<Option<StatusBanner>>,
}

impl KeyExt for MojangSkinItem {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for MojangSkinItem {
    fn render(&self) -> impl IntoElement {
        let active = self.mojang_is_authoritative && self.skin.state == "ACTIVE";
        let img_query = use_cached_image(Some(self.skin.url.clone()), 256);
        let img_bytes = loaded_image(Some(&self.skin.url), &img_query).map(|(_, b)| b);
        let uid = self.account.uid.clone();
        let account = self.account.clone();
        let skin = self.skin.clone();
        let busy = self.busy;
        let status = self.status;

        let action = Button::new()
            .secondary()
            .small()
            .maybe(self.grid, |b| b.width(Size::fill()))
            .disabled(self.is_busy || active)
            .text(if active {
                t("oneclient.skins.card.active")
            } else {
                t("oneclient.skins.card.equip_mojang")
            })
            .on_press(move |_| {
                let acc = account.clone();
                let skin_url = skin.url.clone();
                let skin_var = skin.variant.clone();
                let uid = uid.clone();
                run_cosmetic_task(busy, status, t("oneclient.skins.status.mojang_skin_applied"), async move {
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
            })
            .into_element();

        cosmetic_item_shell(
            self.grid,
            tf(
                "oneclient.skins.sidebar.skin_mojang",
                &[&variant_label(&self.skin.variant)],
            ),
            if active {
                t("oneclient.skins.card.active_on_profile").to_string()
            } else {
                t("oneclient.skins.card.mojang_profile_skin").to_string()
            },
            t("oneclient.skins.card.badge.mojang"),
            active,
            img_bytes,
            [8, 8, 8, 8],
            false,
            None,
            vec![action],
        )
    }
}

#[derive(PartialEq)]
struct SavedSkinItem {
    key: DiffKey,
    account: CosmeticAccount,
    entry: SavedSkinEntry,
    is_microsoft: bool,
    active_client: bool,
    grid: bool,
    is_busy: bool,
    busy: State<bool>,
    status: State<Option<StatusBanner>>,
}

impl KeyExt for SavedSkinItem {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for SavedSkinItem {
    fn render(&self) -> impl IntoElement {
        let thumb = use_saved_asset_bytes(SavedAssetKind::Skin, &self.entry.file_name);
        let uid = self.account.uid.clone();
        let entry = self.entry.clone();
        let account = self.account.clone();
        let busy = self.busy;
        let status = self.status;

        let del_id = entry.id.clone();
        let delete_btn = Button::new()
            .ghost()
            .icon()
            .small()
            .disabled(self.is_busy)
            .tooltip(t("oneclient.skins.card.delete_skin"))
            .child(Icon::new(IconType::Trash01).size(14.).color(colors::fg_muted()))
            .on_press(move |_| {
                let del_id = del_id.clone();
                run_cosmetic_task(busy, status, t("oneclient.skins.status.skin_deleted"), async move {
                    delete_saved_skin(&del_id).await
                });
            })
            .into_element();

        let mut actions = Vec::new();
        if self.is_microsoft {
            let acc = account.clone();
            let file_name = entry.file_name.clone();
            let skin_var = entry.variant.clone();
            let uid = uid.clone();
            actions.push(
                Button::new()
                    .primary()
                    .small()
                    .maybe(self.grid, |b| b.width(Size::flex(1.0)))
                    .disabled(self.is_busy)
                    .text(t("oneclient.skins.card.apply_mojang"))
                    .on_press(move |_| {
                        let acc = acc.clone();
                        let file_name = file_name.clone();
                        let skin_var = skin_var.clone();
                        let uid = uid.clone();
                        run_cosmetic_task(
                            busy,
                            status,
                            t("oneclient.skins.status.skin_uploaded_mojang"),
                            async move {
                                let Some(png) = read_saved_skin_bytes(&file_name).await else {
                                    return Err(oneclient_core::LauncherError::SkinConfig(
                                        t("oneclient.skins.error.saved_skin_missing").to_string(),
                                    ));
                                };
                                let dims = image::load_from_memory(&png)
                                    .map(|img| (img.width(), img.height()));
                                if let Ok((w, h)) = dims
                                    && !matches!((w, h), (64, 64) | (64, 32))
                                {
                                    return Err(oneclient_core::LauncherError::SkinConfig(
                                        tf(
                                            "oneclient.skins.error.mojang_dimensions",
                                            &[&w, &h],
                                        ),
                                    ));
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
                            },
                        );
                    })
                    .into_element(),
            );
        }

        let choice = ClientSkinChoice {
            id: Some(entry.id.clone()),
            name: entry.name.clone(),
            file_name: entry.file_name.clone(),
            variant: entry.variant.clone(),
        };
        let active_client = self.active_client;
        actions.push(
            Button::new()
                .secondary()
                .small()
                .maybe(self.grid, |b| b.width(Size::flex(1.0)))
                .disabled(self.is_busy || active_client)
                .text(if active_client {
                    t("oneclient.skins.card.equipped_client")
                } else if self.is_microsoft {
                    t("oneclient.skins.card.client_side")
                } else {
                    t("oneclient.skins.card.equip_skin")
                })
                .on_press(move |_| {
                    let uid = uid.clone();
                    let choice = choice.clone();
                    run_cosmetic_task(busy, status, t("oneclient.skins.status.client_skin_equipped"), async move {
                        set_account_client_skin(&uid, Some(choice)).await
                    });
                })
                .into_element(),
        );

        cosmetic_item_shell(
            self.grid,
            entry.name.clone(),
            tf(
                "oneclient.skins.card.arms_caption",
                &[&variant_label(&entry.variant)],
            ),
            t("oneclient.skins.card.badge.client"),
            active_client,
            thumb,
            [8, 8, 8, 8],
            false,
            Some(delete_btn),
            actions,
        )
    }
}

#[derive(PartialEq)]
struct OwnedMojangCapeItem {
    key: DiffKey,
    account: CosmeticAccount,
    cape: MojangCape,
    mojang_is_authoritative: bool,
    grid: bool,
    is_busy: bool,
    busy: State<bool>,
    status: State<Option<StatusBanner>>,
}

impl KeyExt for OwnedMojangCapeItem {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for OwnedMojangCapeItem {
    fn render(&self) -> impl IntoElement {
        let active = self.mojang_is_authoritative && self.cape.state == "ACTIVE";
        let img_query = use_cached_image(Some(self.cape.url.clone()), 256);
        let img_bytes = loaded_image(Some(&self.cape.url), &img_query).map(|(_, b)| b);
        let uid = self.account.uid.clone();
        let account = self.account.clone();
        let cape_id = self.cape.id.clone();
        let busy = self.busy;
        let status = self.status;

        let action = Button::new()
            .primary()
            .small()
            .maybe(self.grid, |b| b.width(Size::fill()))
            .disabled(self.is_busy || active)
            .text(if active {
                t("oneclient.skins.card.equipped")
            } else {
                t("oneclient.skins.card.equip_mojang")
            })
            .on_press(move |_| {
                let acc = account.clone();
                let cape_id = cape_id.clone();
                let uid = uid.clone();
                run_cosmetic_task(busy, status, t("oneclient.skins.status.mojang_cape_equipped"), async move {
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
            .into_element();

        cosmetic_item_shell(
            self.grid,
            self.cape.alias.clone(),
            t("oneclient.skins.card.mojang_owned_cape").to_string(),
            t("oneclient.skins.card.badge.mojang"),
            active,
            img_bytes,
            [1, 1, 10, 16],
            true,
            None,
            vec![action],
        )
    }
}

#[derive(PartialEq)]
struct OfficialCapeItem {
    key: DiffKey,
    uid: String,
    preset: &'static OfficialCapePreset,
    active: bool,
    grid: bool,
    is_busy: bool,
    busy: State<bool>,
    status: State<Option<StatusBanner>>,
}

impl KeyExt for OfficialCapeItem {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for OfficialCapeItem {
    fn render(&self) -> impl IntoElement {
        let url = self.preset.texture_url();
        let img_query = use_cached_image(Some(url.clone()), 256);
        let img_bytes = loaded_image(Some(&url), &img_query).map(|(_, b)| b);
        let uid = self.uid.clone();
        let preset_id = self.preset.id;
        let active = self.active;
        let busy = self.busy;
        let status = self.status;

        let action = Button::new()
            .secondary()
            .small()
            .maybe(self.grid, |b| b.width(Size::fill()))
            .disabled(self.is_busy || active)
            .text(if active {
                t("oneclient.skins.card.equipped_free")
            } else {
                t("oneclient.skins.card.equip_free")
            })
            .on_press(move |_| {
                let uid = uid.clone();
                run_cosmetic_task(
                    busy,
                    status,
                    t("oneclient.skins.status.official_cape_equipped"),
                    async move {
                        let state = crate::launcher::state()?;
                        set_account_client_cape_official(
                            &state.services.requester,
                            &uid,
                            preset_id,
                        )
                        .await
                    },
                );
            })
            .into_element();

        cosmetic_item_shell(
            self.grid,
            self.preset.name.to_string(),
            self.preset.year_note.to_string(),
            t("oneclient.skins.filter.source.official"),
            active,
            img_bytes,
            [1, 1, 10, 16],
            true,
            None,
            vec![action],
        )
    }
}

#[derive(PartialEq)]
struct CustomCapeItem {
    key: DiffKey,
    uid: String,
    entry: SavedCapeEntry,
    active: bool,
    grid: bool,
    is_busy: bool,
    busy: State<bool>,
    status: State<Option<StatusBanner>>,
}

impl KeyExt for CustomCapeItem {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for CustomCapeItem {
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
            .tooltip(t("oneclient.skins.card.delete_cape"))
            .child(Icon::new(IconType::Trash01).size(14.).color(colors::fg_muted()))
            .on_press(move |_| {
                let del_id = del_id.clone();
                run_cosmetic_task(busy, status, t("oneclient.skins.status.custom_cape_deleted"), async move {
                    delete_saved_cape(&del_id).await
                });
            })
            .into_element();

        let action = Button::new()
            .secondary()
            .small()
            .maybe(self.grid, |b| b.width(Size::fill()))
            .disabled(self.is_busy || active)
            .text(if active {
                t("oneclient.skins.card.equipped")
            } else {
                t("oneclient.skins.card.equip_cape")
            })
            .on_press(move |_| {
                let uid = uid.clone();
                let cape_id = cape_id.clone();
                run_cosmetic_task(
                    busy,
                    status,
                    t("oneclient.skins.status.custom_cape_equipped"),
                    async move { set_account_client_cape_custom(&uid, &cape_id).await },
                );
            })
            .into_element();

        cosmetic_item_shell(
            self.grid,
            self.entry.name.clone(),
            t("oneclient.skins.card.custom_uploaded_cape").to_string(),
            t("oneclient.skins.card.badge.client"),
            active,
            thumb,
            [1, 1, 10, 16],
            true,
            Some(delete_btn),
            vec![action],
        )
    }
}

fn short_kind_label(account: &MinecraftAccount) -> &'static str {
    match account.kind {
        AccountKind::Microsoft => t("oneclient.skins.sidebar.account_microsoft"),
        AccountKind::Offline => t("oneclient.skins.sidebar.account_offline"),
    }
}

fn matches_needle(haystack: &str, needle: &str) -> bool {
    needle.is_empty() || haystack.to_lowercase().contains(needle)
}

fn variant_label(v: &SkinVariant) -> &'static str {
    match v {
        SkinVariant::Classic => t("oneclient.skins.model.classic"),
        SkinVariant::Slim => t("oneclient.skins.model.slim"),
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
            .add_filter(
                t("oneclient.skins.dialog.filter_images"),
                &["png", "webp", "jpg", "jpeg"],
            )
            .add_filter(t("oneclient.skins.dialog.filter_all"), &["*"])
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
                    let path_disp = path.display().to_string();
                    oneclient_core::LauncherError::SkinConfig(tf(
                        "oneclient.skins.error.read_file",
                        &[&path_disp, &err],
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
        t("oneclient.skins.dialog.choose_skin"),
        name_draft,
        t("oneclient.skins.status.skin_saved_equipped"),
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
        t("oneclient.skins.dialog.choose_cape"),
        name_draft,
        t("oneclient.skins.status.cape_saved_equipped"),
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
        .unwrap_or_else(|| t("oneclient.skins.fallback_custom_name").to_string())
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
    fn switching_tabs_and_layouts_renders_clean_sections() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let _guard = rt.enter();

        fn app() -> Element {
            let mut tab = use_state(|| SkinsTab::Skins);
            let layout = use_state(|| ViewLayout::Grid);
            let query = use_state(String::new);
            let busy = use_state(|| false);
            let status = use_state(|| None::<StatusBanner>);
            let show_upload = use_state(|| None::<UploadKind>);
            let account = CosmeticAccount {
                id: uuid::Uuid::nil(),
                uid: uuid::Uuid::nil().hyphenated().to_string(),
                is_microsoft: false,
            };

            let active = *tab.read();
            let grid = *layout.read() == ViewLayout::Grid;
            let tabs = SkinsTab::ALL.map(|value| {
                TabItem::new(value.label(), active == value).on_press(move |_| tab.set(value))
            });
            let sections = build_catalog_sections(
                &account,
                None,
                &AccountSkinSettings::default(),
                &[],
                &[],
                active,
                SourceFilter::All,
                VariantFilter::All,
                "",
                grid,
                2,
                if grid { CARD_HEIGHT_PX } else { ROW_HEIGHT_PX },
                CARD_GAP_PX,
                false,
                busy,
                status,
                show_upload,
            );

            rect()
                .vertical()
                .width(Size::px(900.))
                .height(Size::px(700.))
                .padding(PAGE_PADDING)
                .spacing(16.)
                .child(page_header(active, false, show_upload))
                .child(toolbar(tabs, query, Some(layout_toggle(layout))))
                .child(
                    ScrollArea::new()
                        .width(Size::fill())
                        .height(Size::flex(1.0))
                        .spacing(18.)
                        .children(sections),
                )
                .into_element()
        }

        let mut test = launch_test(app);
        for _ in 0..3 {
            test.sync_and_update();
        }
        assert!(
            test.find(|_, el| Label::try_downcast(el).filter(|l| l.text == "Skins & Capes"))
                .is_some()
        );
        assert!(
            test.find(|_, el| {
                Label::try_downcast(el).filter(|l| l.text == "Custom Uploaded Skins")
            })
            .is_some()
        );

        let capes_tab = test
            .find(|node, el| {
                Label::try_downcast(el)
                    .filter(|l| l.text == "Capes")
                    .map(|_| node.layout().area)
            })
            .expect("Capes tab must render");
        test.click_cursor((f64::from(capes_tab.center().x), f64::from(capes_tab.center().y)));
        for _ in 0..3 {
            test.sync_and_update();
        }
        assert!(
            test.find(|_, el| {
                Label::try_downcast(el).filter(|l| l.text == "Official Minecraft Capes")
            })
            .is_some()
        );
    }

    #[test]
    fn saved_skin_card_and_status_banner_render_cleanly() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let _guard = rt.enter();

        fn app() -> Element {
            let busy = use_state(|| false);
            let status = use_state(|| {
                Some(StatusBanner::Success(
                    "Uploaded and equipped custom skin (client-side).".to_string(),
                ))
            });
            let show_upload = use_state(|| None::<UploadKind>);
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

            let sections = build_catalog_sections(
                &account,
                None,
                &local,
                &[entry],
                &[],
                SkinsTab::All,
                SourceFilter::All,
                VariantFilter::All,
                "",
                true,
                2,
                CARD_HEIGHT_PX,
                CARD_GAP_PX,
                false,
                busy,
                status,
                show_upload,
            );

            rect()
                .vertical()
                .width(Size::px(900.))
                .height(Size::px(700.))
                .spacing(12.)
                .maybe_child(status.read().as_ref().map(|b| status_banner(b, status)))
                .child(rect().vertical().width(Size::fill()).children(sections))
                .into_element()
        }

        let mut test = launch_test(app);
        for _ in 0..5 {
            test.sync_and_update();
        }
        assert!(
            test.find(|_, el| Label::try_downcast(el).filter(|l| l.text == "Uploaded Skin"))
                .is_some()
        );
        assert!(
            test.find(|_, el| Label::try_downcast(el).filter(|l| l.text == "Equipped (Client)"))
                .is_some()
        );
    }
}
