use std::cell::Cell;
use std::rc::Rc;

use freya::prelude::*;

use super::{border_all_color, section_header, settings_page};
use crate::Route;
use crate::components::{Button, Icon, IconType, brand_mark};
use crate::i18n::{t, tf};
use crate::layout::SearchItem;
use crate::theme::{self, colors, rounded, text_size};
use crate::updater::{UpdateCheckOutcome, available_update, check_for_updates_now};

const UPSTREAM_ONELAUNCHER_URL: &str = "https://github.com/Polyfrost/OneLauncher";

#[derive(PartialEq)]
pub struct SettingsAbout;

impl Component for SettingsAbout {
    fn render(&self) -> impl IntoElement {
        let mut checking = use_state(|| false);
        let mut update_status = use_state(|| {
            available_update()
                .map(|u| tf("oneclient.settings.about.updates.available", &[&u.version]))
        });
        let alive = use_hook(|| Rc::new(Cell::new(true)));
        let alive_drop = Rc::clone(&alive);
        use_drop(move || {
            alive_drop.set(false);
        });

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

        let is_checking = *checking.read();
        let update_subtitle = update_status
            .read()
            .clone()
            .unwrap_or_else(|| t("oneclient.settings.about.updates.subtitle").to_string());

        let alive_check = Rc::clone(&alive);
        let check_button = Button::new()
            .primary()
            .small()
            .disabled(is_checking)
            .text(if is_checking {
                t("oneclient.settings.about.updates.checking")
            } else {
                t("oneclient.settings.about.updates.button")
            })
            .on_press(move |_| {
                if *checking.peek() {
                    return;
                }
                checking.set(true);
                update_status.set(Some(
                    t("oneclient.settings.about.updates.checking").to_string(),
                ));
                let alive = Rc::clone(&alive_check);
                spawn_in_window(async move {
                    let events = crate::launcher::state()
                        .map(|s| s.services.events.clone())
                        .unwrap_or_else(|_| oneclient_events::EventBus::channel().0);
                    let outcome = check_for_updates_now(events).await;
                    if !alive.get() {
                        return;
                    }
                    let text = match outcome {
                        UpdateCheckOutcome::UpToDate(v) => {
                            tf("oneclient.settings.about.updates.up_to_date", &[&v])
                        }
                        UpdateCheckOutcome::Available { version, .. } => {
                            tf("oneclient.settings.about.updates.available", &[&version])
                        }
                        UpdateCheckOutcome::Downloaded { version } => {
                            tf("oneclient.settings.about.updates.downloaded", &[&version])
                        }
                        UpdateCheckOutcome::Failed(err) => {
                            tf("oneclient.settings.about.updates.failed", &[&err])
                        }
                    };
                    update_status.set(Some(text));
                    checking.set(false);
                });
            });

        let releases_button = Button::new()
            .secondary()
            .small()
            .text(t("oneclient.settings.about.links.github_releases"))
            .on_press(|_| {
                crate::platform::open_url(
                    crate::constants::RELEASES_URL
                        .unwrap_or("https://github.com/iHaivq/AMClauncher/releases"),
                );
            });

        let updates_actions = rect()
            .horizontal()
            .cross_align(Alignment::Center)
            .spacing(8.)
            .child(releases_button)
            .child(check_button)
            .into_element();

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
            .child(section_header(t("oneclient.settings.about.section.updates")))
            .child(about_card(
                IconType::DownloadCloud02,
                t("oneclient.settings.about.updates.title"),
                update_subtitle,
                Some(updates_actions),
            ))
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
    title: impl Into<String>,
    subtitle: impl Into<String>,
    trailing: Option<Element>,
) -> Element {
    let title = title.into();
    let subtitle = subtitle.into();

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
            "updates",
            "github",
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

#[cfg(test)]
mod tests {
    use freya_testing::prelude::*;

    use super::*;

    #[test]
    fn about_page_renders_updates_and_credits() {
        let _rt = tokio::runtime::Runtime::new().unwrap();
        let _guard = _rt.enter();

        fn app() -> Element {
            rect()
                .width(Size::px(900.))
                .height(Size::px(700.))
                .child(SettingsAbout)
                .into_element()
        }

        let mut test = launch_test(app);
        for _ in 0..4 {
            test.sync_and_update();
        }
        assert!(
            test.find(|_, el| Label::try_downcast(el).filter(|l| l.text == "GitHub Releases"))
                .is_some()
        );
        assert!(
            test.find(|_, el| Label::try_downcast(el).filter(|l| l.text == "Check for Updates"))
                .is_some()
        );
    }
}
