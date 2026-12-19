//! Moyo ZIP destination dialog, backed by the upstream archive queue.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{AppContext, Context};
use rust_i18n::t;

use super::{Explorer, spawn_thread};

/// Destination and completion behavior for the Explorer-style ZIP dialog.
pub(super) struct ExtractDialog {
    archive: PathBuf,
    destination: gpui::Entity<crate::text_input::TextInput>,
    focus: gpui::FocusHandle,
    show: bool,
    browsing: bool,
    invalid: bool,
    _input: gpui::Subscription,
}

impl Explorer {
    pub(super) fn show_zip_extract_dialog(
        &mut self,
        file: PathBuf,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        use crate::text_input::{InputEvent, TextInput};
        use gpui::Focusable as _;
        let Some((parent, name)) = file.parent().zip(file.file_name()) else {
            return;
        };
        let initial = parent.join(arke_core::archive::folder_name_for(&name.to_string_lossy()));
        let destination = cx.new(|cx| {
            let mut input = TextInput::new("", cx);
            input.set_text(initial.to_string_lossy().into_owned(), cx);
            input
        });
        let input = cx.subscribe_in(
            &destination,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Confirm => this.confirm_zip_extract(window, cx),
                InputEvent::Cancel => this.dismiss_zip_extract(window, cx),
                InputEvent::Changed => {
                    if let Some(dialog) = this.zip_extract.as_mut() {
                        dialog.invalid = false;
                        cx.notify();
                    }
                }
            },
        );
        window.focus(&destination.focus_handle(cx), cx);
        self.zip_extract = Some(ExtractDialog {
            archive: file,
            destination,
            focus: cx.focus_handle(),
            show: true,
            browsing: false,
            invalid: false,
            _input: input,
        });
        cx.notify();
    }

    fn dismiss_zip_extract(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        self.zip_extract = None;
        window.focus(&self.list_focus, cx);
        cx.notify();
    }

    fn confirm_zip_extract(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.zip_extract.as_mut() else {
            return;
        };
        if dialog.browsing {
            return;
        }
        let dest = PathBuf::from(dialog.destination.read(cx).text().trim());
        if !dest.is_absolute() || arke_core::site::off_disk(&dest) {
            dialog.invalid = true;
            cx.notify();
            return;
        }
        let (archive, show) = (dialog.archive.clone(), dialog.show);
        self.dismiss_zip_extract(window, cx);
        self.extract_archive_to(archive, false, None, Some((dest, show)), cx);
    }

    fn browse_zip_destination(&mut self, window: &gpui::Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.zip_extract.as_mut() else {
            return;
        };
        if dialog.browsing {
            return;
        }
        dialog.browsing = true;
        let request = crate::shell::PickRequest {
            directories: true,
            title: t!("zip_extract.destination").into_owned(),
            filter_name: String::new(),
            patterns: String::new(),
            folder: dialog.archive.parent().map(Path::to_path_buf),
        };
        let owner = Self::owner_from(window);
        let shell = Arc::clone(&self.services.shell);
        let destination = dialog.destination.clone();
        let (tx, rx) = flume::bounded(1);
        spawn_thread("zip-destination", move || {
            let _ = tx.send(shell.pick_file(&request, owner));
        });
        cx.spawn(async move |this, cx| {
            let result = rx.recv_async().await;
            let _ = this.update(cx, |this, cx| {
                let Some(dialog) = this.zip_extract.as_mut() else {
                    return;
                };
                if dialog.destination != destination {
                    return;
                }
                dialog.browsing = false;
                match result {
                    Ok(Ok(Some(path))) => dialog.destination.update(cx, |input, cx| {
                        input.set_text(path.to_string_lossy().into_owned(), cx);
                    }),
                    Ok(Err(error)) => {
                        log::warn!("ZIP destination picker: {error}");
                        dialog.invalid = true;
                    }
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn render_zip_extract_dialog(
        &self,
        window: &gpui::Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        use crate::components::{Button, Checkbox, Dialog, DialogButtons, error_line};
        use crate::net_dialog::{field, label};
        use crate::theme;
        use gpui::{IntoElement as _, div, prelude::*};
        let dialog = self.zip_extract.as_ref()?;
        let weak = cx.entity().downgrade();
        Some(
            Dialog::new("zip-extract", t!("zip_extract.title").into_owned())
                .focus_scope(&dialog.focus)
                .on_dismiss(cx.listener(|this, _: &gpui::MouseDownEvent, window, cx| {
                    this.dismiss_zip_extract(window, cx);
                }))
                .child(label(t!("zip_extract.destination").into_owned()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme::s_8())
                        .child(div().flex_1().min_w_0().child(field(
                            &dialog.destination,
                            window,
                            cx,
                        )))
                        .child(
                            Button::new("zip-browse", t!("zip_extract.browse").into_owned())
                                .on_click(cx.listener(|this, _: &gpui::ClickEvent, window, cx| {
                                    this.browse_zip_destination(window, cx);
                                })),
                        ),
                )
                .child(
                    Checkbox::new(
                        "zip-show-after",
                        t!("zip_extract.show_after").into_owned(),
                        dialog.show,
                    )
                    .key_stop()
                    .on_toggle(move |value, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            if let Some(dialog) = this.zip_extract.as_mut() {
                                dialog.show = value;
                                cx.notify();
                            }
                        });
                    }),
                )
                .when(dialog.invalid, |d| {
                    d.child(error_line(
                        t!("zip_extract.invalid_destination").into_owned(),
                    ))
                })
                .buttons(DialogButtons::new(
                    Button::new("zip-cancel", t!("confirm.cancel").into_owned()).on_click(
                        cx.listener(|this, _: &gpui::ClickEvent, window, cx| {
                            this.dismiss_zip_extract(window, cx);
                        }),
                    ),
                    Button::new("zip-confirm", t!("zip_extract.confirm").into_owned()).on_click(
                        cx.listener(|this, _: &gpui::ClickEvent, window, cx| {
                            this.confirm_zip_extract(window, cx);
                        }),
                    ),
                ))
                .into_any_element(),
        )
    }
}
