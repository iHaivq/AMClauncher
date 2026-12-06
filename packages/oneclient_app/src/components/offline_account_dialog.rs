use freya::prelude::*;
use freya::query::{MutationStateData, UseMutation};

use crate::components::{Button, Icon, IconType, OverlayPopup, TextInput};
use crate::hooks::{AddOfflineAccountKeys, AddOfflineAccountMutation, use_add_offline_account};
use crate::i18n::t;
use crate::theme::{colors, rounded, text_size};
use crate::ui::border_all_color;

/// Controller for opening and rendering the shared offline account modal.
#[derive(Clone, Copy)]
pub struct OfflineAccountModal {
    username: State<String>,
    open: State<bool>,
    closing: State<bool>,
    show_error: State<bool>,
    add_offline: UseMutation<AddOfflineAccountMutation>,
}

impl OfflineAccountModal {
    pub fn open(mut self) {
        self.username.set(String::new());
        self.closing.set(false);
        self.show_error.set(false);
        self.open.set(true);
    }

    pub fn popup(self) -> Option<Element> {
        self.open
            .read()
            .then(|| offline_dialog(self).into_element())
    }

    fn close(mut self) {
        self.closing.set(false);
        self.show_error.set(false);
        self.open.set(false);
    }

    fn submit(mut self) {
        let name = self.username.peek().trim().to_string();
        if name.is_empty() {
            return;
        }
        self.show_error.set(true);
        self.closing.set(true);
        self.add_offline
            .mutate(AddOfflineAccountKeys { username: name });
    }
}

pub fn use_offline_account_modal() -> OfflineAccountModal {
    let add_offline = use_add_offline_account();
    let mut username = use_state(String::new);
    let mut open = use_state(|| false);
    let mut closing = use_state(|| false);
    let mut show_error = use_state(|| false);

    use_side_effect(move || {
        if !*closing.read() {
            return;
        }
        match &*add_offline.read().state() {
            MutationStateData::Settled { res: Ok(_), .. } => {
                closing.set(false);
                show_error.set(false);
                open.set(false);
                username.set(String::new());
            }
            MutationStateData::Settled { res: Err(_), .. } => {
                closing.set(false);
            }
            _ => {}
        }
    });

    OfflineAccountModal {
        username,
        open,
        closing,
        show_error,
        add_offline,
    }
}

fn offline_dialog(modal: OfflineAccountModal) -> impl IntoElement {
    let trimmed = modal.username.read().trim().to_string();
    let can_submit = !trimmed.is_empty() && !*modal.closing.read();
    let uuid_preview =
        (!trimmed.is_empty()).then(|| oneclient_auth::offline_uuid(&trimmed).to_string());
    let error = (*modal.show_error.read())
        .then(|| match &*modal.add_offline.read().state() {
            MutationStateData::Settled { res: Err(err), .. } => Some(err.to_string()),
            MutationStateData::Loading {
                res: Some(Err(err)),
            } => Some(err.to_string()),
            _ => None,
        })
        .flatten();

    OverlayPopup::new()
        .on_close(move |()| modal.close())
        .child(
            rect()
                .width(Size::window_percent(100.))
                .height(Size::window_percent(100.))
                .center()
                .child(
                    rect()
                        .vertical()
                        .width(Size::px(380.))
                        .max_width(Size::window_percent(90.))
                        .spacing(16.)
                        .padding(Gaps::new_all(20.))
                        .corner_radius(rounded(16.))
                        .background(colors::page_elevated())
                        .border(border_all_color(1., colors::component_border()))
                        .child(
                            label()
                                .text(t("oneclient.settings.accounts.offline.title"))
                                .font_size(text_size(18.))
                                .font_weight(FontWeight::SEMI_BOLD)
                                .color(colors::fg_primary()),
                        )
                        .child(
                            rect()
                                .vertical()
                                .width(Size::fill())
                                .spacing(6.)
                                .child(field_label(t(
                                    "oneclient.settings.accounts.offline.username",
                                )))
                                .child(
                                    TextInput::new(modal.username)
                                        .placeholder(t(
                                            "oneclient.settings.accounts.offline.username_placeholder",
                                        ))
                                        .on_submit(move |_| modal.submit()),
                                ),
                        )
                        .child(
                            rect()
                                .vertical()
                                .width(Size::fill())
                                .spacing(6.)
                                .child(field_label("UUID"))
                                .child(
                                    label()
                                        .text(uuid_preview.unwrap_or_else(|| "-".to_string()))
                                        .font_size(text_size(12.))
                                        .color(colors::fg_secondary()),
                                ),
                        )
                        .map(error, |el, msg| {
                            el.child(
                                rect()
                                    .horizontal()
                                    .width(Size::fill())
                                    .content(Content::Flex)
                                    .cross_align(Alignment::Center)
                                    .spacing(6.)
                                    .child(
                                        Icon::new(IconType::AlertTriangle)
                                            .size(13.)
                                            .color(colors::danger()),
                                    )
                                    .child(
                                        label()
                                            .text(msg)
                                            .font_size(text_size(12.))
                                            .width(Size::flex(1.0))
                                            .color(colors::danger()),
                                    ),
                            )
                        })
                        .child(
                            rect()
                                .horizontal()
                                .width(Size::fill())
                                .main_align(Alignment::End)
                                .spacing(8.)
                                .child(
                                    Button::new()
                                        .ghost()
                                        .on_press(move |_| modal.close())
                                        .text(t("oneclient.common.cancel")),
                                )
                                .child(
                                    Button::new()
                                        .primary()
                                        .enabled(can_submit)
                                        .on_press(move |_| modal.submit())
                                        .child(Icon::new(IconType::Plus).size(16.))
                                        .text(t("oneclient.settings.accounts.offline.confirm")),
                                ),
                        ),
                ),
        )
        .into_element()
}

fn field_label(text: &str) -> impl IntoElement {
    label()
        .text(text.to_string())
        .font_size(text_size(11.))
        .font_weight(FontWeight::MEDIUM)
        .color(colors::fg_secondary())
        .into_element()
}
