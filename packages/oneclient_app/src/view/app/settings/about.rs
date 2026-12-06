use freya::prelude::*;

use super::{border_all_color, section_header, settings_page};
use crate::Route;
use crate::components::{Button, Icon, IconType, brand_mark};
use crate::i18n::{t, tf};
use crate::layout::SearchItem;
use crate::theme::{self, colors, rounded, text_size};

const UPSTREAM_ONELAUNCHER_URL: &str = "https://github.com/Polyfrost/OneLauncher";

#[derive(PartialEq)]
pub struct SettingsAbout;

impl Component for SettingsAbout {
    fn render(&self) -> impl IntoElement {
        let hero = rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(16.)
            .padding(Gaps::new_all(18.))
            .corner_radius(rounded(12.))
            .background(colors::page_elevated())
            .border(border_all_color(1., colors::component_border()))
            .child(brand_mark(52.))
            .child(
                rect()
                    .vertical()
                    .width(Size::flex(1.0))
                    .min_width(Size::px(0.))
                    .spacing(4.)
                    .child(theme::wordmark(170., 30., colors::fg_primary()))
                    .child(
                        label()
                            .text(tf(
                                "oneclient.settings.about.hero.version",
                                &[&oneclient_common::constants::RELEASE_VERSION],
                            ))
                            .font_size(text_size(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .color(colors::brand_light()),
                    )
                    .child(
                        label()
                            .text(t("oneclient.settings.about.hero.subtitle"))
                            .font_size(text_size(13.))
                            .color(colors::fg_secondary()),
                    ),
            );

        let discord_button = Button::new()
            .primary()
            .small()
            .text(t("oneclient.settings.about.links.discord"))
            .on_press(|_| crate::platform::open_url(oneclient_common::constants::DISCORD_URL))
            .into_element();

        let upstream_button = Button::new()
            .secondary()
            .small()
            .text(t("oneclient.settings.about.links.github_upstream"))
            .on_press(|_| crate::platform::open_url(UPSTREAM_ONELAUNCHER_URL))
            .into_element();

        settings_page()
            .child(hero)
            .child(section_header(t("oneclient.settings.about.section.credits")))
            .child(about_card(
                IconType::Brush01,
                t("oneclient.settings.about.author.title"),
                t("oneclient.settings.about.author.subtitle"),
                Some(discord_button),
            ))
            .child(about_card(
                IconType::InfoCircle,
                t("oneclient.settings.about.attribution.title"),
                t("oneclient.settings.about.attribution.subtitle"),
                Some(upstream_button),
            ))
            .child(about_card(
                IconType::CodeSnippet02,
                t("oneclient.settings.about.tech.title"),
                t("oneclient.settings.about.tech.subtitle"),
                None,
            ))
            .into_element()
    }
}

fn about_card(
    icon: IconType,
    title: &'static str,
    subtitle: &'static str,
    trailing: Option<Element>,
) -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(14.)
        .padding(Gaps::new_symmetric(14., 16.))
        .corner_radius(rounded(10.))
        .background(colors::component_bg())
        .border(border_all_color(1., colors::component_border()))
        .child(
            rect()
                .width(Size::px(36.))
                .height(Size::px(36.))
                .center()
                .corner_radius(rounded(8.))
                .background(colors::brand_surface())
                .child(Icon::new(icon).size(18.).color(colors::brand_light())),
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
                        .font_weight(FontWeight::SEMI_BOLD)
                        .color(colors::fg_primary()),
                )
                .child(
                    label()
                        .text(subtitle)
                        .font_size(text_size(12.))
                        .color(colors::fg_secondary()),
                ),
        )
        .maybe_child(trailing)
        .into_element()
}

inventory::submit! {
    SearchItem {
        id: "settings.about",
        icon: IconType::InfoCircle,
        title: "oneclient.layout.settings.tab.about",
        description: "oneclient.settings.about.search_description",
        keywords: &[
            "about",
            "amc",
            "amc studio",
            "studio",
            "credits",
            "author",
            "fork",
            "oneclient",
            "onelauncher",
            "license",
        ],
        route: Route::SettingsAbout {},
    }
}
