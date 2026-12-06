use freya::prelude::*;
use oneclient_auth::MinecraftAccount;

use crate::components::{
    Avatar, Button, Icon, IconType, use_microsoft_login, use_offline_account_modal,
};
use crate::hooks::{
    RemoveAccountKeys, try_default_account, use_current_account, use_remove_account,
};
use crate::i18n::t;
use crate::routes::Route;
use crate::theme::{colors, text_size};
use crate::view::onboarding::{
    onboarding_illustration, onboarding_nav, onboarding_page, step_heading,
};

#[derive(PartialEq)]
pub struct OnboardingAccount;

impl Component for OnboardingAccount {
    fn render(&self) -> impl IntoElement {
        let account_query = use_current_account();
        let msa = use_microsoft_login();
        let offline = use_offline_account_modal();
        let remove = use_remove_account();

        let account = try_default_account(&account_query);
        let has_account = account.is_some();

        let content = rect()
            .vertical()
            .width(Size::fill())
            .spacing(24.)
            .child(step_heading(
                t("oneclient.onboarding.account.title"),
                t("oneclient.onboarding.account.subtitle"),
            ))
            .child(match &account {
                Some(account) => {
                    let account_id = account.id;
                    account_preview(account, move |_| {
                        remove.mutate(RemoveAccountKeys { id: account_id });
                    })
                }
                None => {
                    let start = msa.clone();
                    sign_in_card(
                        msa.pending,
                        msa.error.clone(),
                        move |_| start.start(),
                        move |_| offline.open(),
                    )
                    .into_element()
                }
            })
            .into_element();

        let page = onboarding_page(
            onboarding_illustration(IconType::OnboardingAccount),
            content,
            onboarding_nav(
                Some(Route::OnboardingLanguage {}),
                Route::OnboardingBundlePicker {},
                has_account,
            ),
        );

        rect()
            .width(Size::fill())
            .height(Size::fill())
            .child(page)
            .maybe_child(offline.popup())
            .maybe_child(msa.popup())
    }
}

fn account_preview(
    account: &MinecraftAccount,
    on_remove: impl FnMut(Event<PressEventData>) + 'static,
) -> Element {
    let kind_text = if account.is_microsoft() {
        "Microsoft"
    } else {
        t("oneclient.settings.accounts.kind.offline")
    };

    rect()
        .horizontal()
        .width(Size::fill())
        .cross_align(Alignment::Center)
        .spacing(24.)
        .child(
            rect()
                .horizontal()
                .width(Size::flex(1.0))
                .spacing(12.)
                .cross_align(Alignment::Center)
                .child(
                    Avatar::new(account.id.to_string())
                        .width(Size::px(48.))
                        .height(Size::px(48.)),
                )
                .child(
                    rect()
                        .vertical()
                        .spacing(4.)
                        .child(
                            label()
                                .text(account.username.clone())
                                .font_size(text_size(16.))
                                .font_weight(FontWeight::SEMI_BOLD)
                                .color(colors::fg_primary()),
                        )
                        .child(
                            label()
                                .text(format!("{kind_text} · {}", account.id))
                                .font_size(text_size(12.))
                                .color(colors::fg_secondary()),
                        ),
                ),
        )
        .child(
            Button::new()
                .ghost()
                .icon()
                .tooltip(t("oneclient.settings.accounts.remove"))
                .on_press(on_remove)
                .child(
                    Icon::new(IconType::Trash01)
                        .size(18.)
                        .color(colors::fg_secondary()),
                ),
        )
        .into_element()
}

fn sign_in_card(
    pending: bool,
    error: Option<String>,
    on_add_microsoft: impl FnMut(Event<PressEventData>) + 'static,
    on_add_offline: impl FnMut(Event<PressEventData>) + 'static,
) -> impl IntoElement {
    rect()
        .vertical()
        .spacing(12.)
        .cross_align(Alignment::Start)
        .child(
            Button::new()
                .primary()
                .large()
                .enabled(!pending)
                .on_press(on_add_microsoft)
                .child(Icon::new(IconType::Globe01).size(16.))
                .text(if pending {
                    t("oneclient.onboarding.account.signing_in")
                } else {
                    t("oneclient.onboarding.account.add")
                }),
        )
        .child(
            Button::new()
                .secondary()
                .large()
                .on_press(on_add_offline)
                .child(Icon::new(IconType::Users01).size(16.))
                .text(t("oneclient.onboarding.account.add_offline")),
        )
        .maybe_child(error.map(|message| {
            rect()
                .horizontal()
                .cross_align(Alignment::Center)
                .spacing(6.)
                .child(
                    Icon::new(IconType::AlertTriangle)
                        .size(13.)
                        .color(colors::danger()),
                )
                .child(
                    label()
                        .text(message)
                        .font_size(text_size(12.))
                        .color(colors::danger()),
                )
                .into_element()
        }))
        .into_element()
}
