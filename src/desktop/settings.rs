use super::management::{DnsPreset, EditTarget, NetworkRoute};
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SettingsSection {
    Downloads,
    Appearance,
    Network,
    Automation,
    Import,
    About,
}

impl SettingsSection {
    const ALL: [Self; 6] = [
        Self::Downloads,
        Self::Appearance,
        Self::Network,
        Self::Automation,
        Self::Import,
        Self::About,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Downloads => "Downloads",
            Self::Appearance => "Appearance",
            Self::Network => "Network & remote access",
            Self::Automation => "Automation & startup",
            Self::Import => "Import library",
            Self::About => "About Fero",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Downloads => "download-minimalistic",
            Self::Appearance => "palette",
            Self::Network => "global",
            Self::Automation => "clock-circle",
            Self::Import => "import",
            Self::About => "danger-circle",
        }
    }
}

#[derive(Clone, Copy)]
enum SettingsForm {
    Limits,
    Schedule,
    Route,
    Lan,
    Rss,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NetworkChoice {
    Vpn,
    Lan,
}

impl NetworkChoice {
    fn field(self) -> (SettingsForm, usize) {
        match self {
            Self::Vpn => (SettingsForm::Route, 3),
            Self::Lan => (SettingsForm::Lan, 0),
        }
    }
}

fn settings_sidebar_width(width: Pixels) -> Pixels {
    px(if width >= px(1220.) { 300. } else { 248. })
}

fn settings_form_width(window: &Window) -> Pixels {
    let width = window.viewport_size().width;
    if narrow_settings(window) {
        width - px(72.)
    } else {
        (width - settings_sidebar_width(width) - px(80.)).min(px(840.)) - px(40.)
    }
}

fn narrow_settings(window: &Window) -> bool {
    window.viewport_size().width < px(732.)
}

fn import_destination_status(
    item: &fero::MigrationItem,
    invalid: bool,
    checked: Option<fero::ImportDestination>,
) -> fero::ImportDestination {
    use fero::ImportDestination::*;
    if invalid {
        Unavailable
    } else {
        checked.unwrap_or(if item.missing { MissingFiles } else { Ready })
    }
}

fn import_has_problem(item: &fero::MigrationItem, status: fero::ImportDestination) -> bool {
    !item.duplicate && (item.bytes.is_empty() || status != fero::ImportDestination::Ready)
}

fn import_visible_rows(
    items: &[fero::MigrationItem],
    invalid: &HashSet<usize>,
    checked: &std::collections::HashMap<usize, fero::ImportDestination>,
    problems_only: bool,
) -> Vec<usize> {
    items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let status = import_destination_status(
                item,
                invalid.contains(&index),
                checked.get(&index).copied(),
            );
            (!problems_only || import_has_problem(item, status)).then_some(index)
        })
        .collect()
}

impl Desktop {
    fn current_settings_section(&self, window: &Window) -> Option<SettingsSection> {
        self.settings_section
            .or_else(|| (!narrow_settings(window)).then_some(SettingsSection::Downloads))
    }

    pub(super) fn reviewing_import(&self) -> bool {
        self.settings_section == Some(SettingsSection::Import) && self.migration.is_some()
    }

    pub(super) fn prepare_settings_forms(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.settings || !self.management_loaded {
            return;
        }
        let forms: &[_] = match self.current_settings_section(window) {
            Some(SettingsSection::Downloads) => &[SettingsForm::Limits, SettingsForm::Schedule],
            Some(SettingsSection::Network) => &[SettingsForm::Route, SettingsForm::Lan],
            Some(SettingsSection::Automation) => &[SettingsForm::Rss],
            _ => &[],
        };
        for &form in forms {
            if self.settings_forms[form as usize].is_none() {
                let editor = match form {
                    SettingsForm::Limits => self.library_editor(cx),
                    SettingsForm::Schedule => self.schedule_editor(cx),
                    SettingsForm::Route => self.network_editor(cx),
                    SettingsForm::Lan => self.web_editor(cx),
                    SettingsForm::Rss => self.feed_editor(
                        self.management
                            .subscriptions
                            .first()
                            .map(|feed| feed.url.clone()),
                        cx,
                    ),
                };
                self.settings_forms[form as usize] = Some(editor);
            }
        }
    }

    pub(crate) fn show_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings_section(SettingsSection::About, window, cx);
    }

    pub(super) fn open_settings_section(
        &mut self,
        section: SettingsSection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.draft.is_some() || self.editor.is_some() {
            return;
        }
        if !self.settings {
            self.show_settings(true, window, cx);
        }
        if self.settings_section != Some(section) {
            if section == SettingsSection::Network {
                self.send(Command::InspectNetwork(true), cx);
            } else {
                self.web_password = None;
                self.close_network_choices(cx);
            }
        }
        self.settings_section = Some(section);
        self.settings_recent = section;
        self.settings_scroll.set_offset(Point::default());
        window.focus(&self.focus);
        cx.notify();
    }

    pub(super) fn back_from_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if narrow_settings(window) && self.settings_section.take().is_some() {
            self.close_network_choices(cx);
            self.settings_scroll.set_offset(Point::default());
            window.focus(&self.focus);
            cx.notify();
        } else {
            self.show_settings(false, window, cx);
        }
    }

    pub(super) fn close_network_choices(&mut self, cx: &mut Context<Self>) {
        self.network_choices_open = None;
        self.network_interfaces = None;
        let _ = self.commands.send(Command::InspectNetwork(false));
        cx.notify();
    }

    fn settings_categories(&self, narrow: bool, palette: Palette, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(if narrow { px(8.) } else { px(4.) })
            .children(
                SettingsSection::ALL
                    .into_iter()
                    .enumerate()
                    .map(|(index, section)| {
                        let active = !narrow
                            && self.settings_section.unwrap_or(SettingsSection::Downloads)
                                == section;
                        let recent = narrow && self.settings_recent == section;
                        let summary = match section {
                            SettingsSection::Downloads => self
                                .preferences
                                .default_folder
                                .as_ref()
                                .and_then(|path| path.file_name())
                                .map_or_else(
                                    || "~/Downloads".into(),
                                    |name| name.to_string_lossy().into_owned(),
                                ),
                            SettingsSection::Appearance => match self.preferences.theme {
                                Theme::System => "System",
                                Theme::Light => "Yard",
                                Theme::Dark => "Depot",
                            }
                            .into(),
                            SettingsSection::Network if !active && self.management_loaded => {
                                NetworkRoute::from_settings(&self.management.active_network)
                                    .label()
                                    .into()
                            }
                            SettingsSection::Automation if self.management_loaded => {
                                let feeds = self.management.subscriptions.len();
                                format!("{feeds} {}", if feeds == 1 { "feed" } else { "feeds" })
                            }
                            SettingsSection::About => crate::about::VERSION.into(),
                            _ => String::new(),
                        };
                        let color = if active { palette.paper } else { palette.ink };
                        let interaction = if active {
                            Palette {
                                hover: palette.ink,
                                ..palette
                            }
                        } else {
                            palette
                        };
                        control(("settings-category", index), interaction)
                            .rounded(px(13.))
                            .px_3()
                            .min_h(px(if narrow { 46. } else { 40. }))
                            .gap_2()
                            .text_size(px(13.))
                            .text_color(color)
                            .child(icon(section.icon(), color, 16.))
                            .child(div().flex_1().min_w_0().child(section.label()))
                            .when(!summary.is_empty(), |el| {
                                el.child(
                                    div()
                                        .max_w(px(91.))
                                        .truncate()
                                        .font_family(MONO_FONT)
                                        .text_size(px(10.))
                                        .text_color(if active {
                                            palette.paper
                                        } else {
                                            palette.quiet
                                        })
                                        .child(summary),
                                )
                            })
                            .when(narrow, |el| {
                                el.bg(if recent { palette.select } else { palette.rail })
                                    .child(quiet("›", palette))
                            })
                            .when(active, |el| {
                                el.bg(palette.ink).font_weight(FontWeight::BOLD)
                            })
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.open_settings_section(section, window, cx);
                            }))
                    }),
            )
    }

    pub(super) fn settings_sidebar(
        &self,
        palette: Palette,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id("settings-sidebar")
            .flex()
            .flex_col()
            .flex_none()
            .min_h_0()
            .w(settings_sidebar_width(window.viewport_size().width))
            .gap_4()
            .px_3()
            .pt(px(25.))
            .pb_4()
            .overflow_y_scroll()
            .bg(palette.paper)
            .child(div().child(self.back_settings_button("Back to library", false, palette, cx)))
            .child(div().px_3().child(self.heading("Settings", 24.)))
            .child(self.settings_categories(false, palette, cx))
    }

    fn back_settings_button(
        &self,
        label: &'static str,
        filled: bool,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        control("settings-back", palette)
            .rounded_full()
            .h(px(32.))
            .px_3()
            .text_sm()
            .text_color(palette.quiet)
            .when(filled, |el| el.bg(palette.field))
            .child(icon_label("arrow-left", label, palette.quiet))
            .on_click(cx.listener(|view, _, window, cx| view.back_from_settings(window, cx)))
    }

    pub(super) fn settings(
        &self,
        palette: Palette,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let width = window.viewport_size().width;
        let narrow = narrow_settings(window);
        let review = self.reviewing_import();
        let section = self.current_settings_section(window);
        let wide_gap = px(if narrow { 12. } else { 24. });
        let panel = match section {
            Some(SettingsSection::Downloads) => div()
                .flex()
                .flex_col()
                .gap(wide_gap)
                .child(self.download_settings(palette, window, cx))
                .child(self.magnet_settings(palette, narrow, cx))
                .child(self.transfer_limits(palette, window, cx))
                .child(self.schedule_settings(palette, window, cx)),
            Some(SettingsSection::Appearance) => self.appearance_settings(palette, window, cx),
            Some(SettingsSection::Network) => div()
                .flex()
                .flex_col()
                .gap(px(28.))
                .child(self.network_settings(palette, window, cx))
                .child(self.lan_settings(palette, window, cx)),
            Some(SettingsSection::Automation) => div()
                .flex()
                .flex_col()
                .gap(wide_gap)
                .child(self.watched_folders(palette, cx))
                .child(self.rss_settings(palette, window, cx))
                .child(self.startup_settings(palette, cx)),
            Some(SettingsSection::Import) => self.import_settings(palette, window, cx),
            Some(SettingsSection::About) => self.about_settings(palette, cx),
            None => self.settings_categories(true, palette, cx),
        };
        div()
            .id("settings-page")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.settings_scroll)
            .px(px(if narrow { 16. } else { 40. }))
            .pt(px(if narrow { 18. } else { 28. }))
            .pb(px(44.))
            .child(
                div()
                    .w_full()
                    .max_w(px(if review {
                        1440.
                    } else if section == Some(SettingsSection::Automation) {
                        880.
                    } else {
                        840.
                    }))
                    .flex()
                    .flex_col()
                    .gap(wide_gap)
                    .when(!review, |outer| {
                        outer.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .when(narrow && section.is_none(), |el| {
                                    el.child(
                                        self.back_settings_button("Library", true, palette, cx)
                                            .flex_none(),
                                    )
                                })
                                .child(
                                    self.heading(
                                        section.map_or("Settings", SettingsSection::label),
                                        if narrow {
                                            24.
                                        } else {
                                            heading_size(width, 32.)
                                        },
                                    )
                                    .min_w_0()
                                    .when(narrow && section.is_some(), |el| el.flex_1()),
                                )
                                .when(narrow && section.is_some(), |el| {
                                    el.child(
                                        self.back_settings_button("Settings", true, palette, cx)
                                            .flex_none(),
                                    )
                                }),
                        )
                    })
                    .child(panel),
            )
    }

    fn about_settings(&self, palette: Palette, cx: &Context<Self>) -> Div {
        use crate::about;

        settings_card(palette)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(img(BRAND).size(px(56.)).flex_none())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(self.heading("Fero", 24.))
                            .child(quiet(format!("Version {}", about::VERSION), palette)),
                    ),
            )
            .child("A native BitTorrent client for everyday downloads and large libraries.")
            .child(quiet(about::NAME_ORIGIN, palette))
            .child(self.heading("Credits", 18.))
            .child(about::CORE_CREDIT)
            .child(
                "Bricolage Grotesque, Onest, and JetBrains Mono by their project authors · SIL Open Font License 1.1.",
            )
            .child(about::SOLAR_CREDIT)
            .child(
                div().flex().flex_wrap().gap_2().children(
                    [
                        ("Solar Icons source", about::SOLAR_SOURCE),
                        ("CC BY 4.0 license", about::SOLAR_LICENSE),
                    ]
                    .into_iter()
                    .enumerate()
                    .map(|(index, (label, url))| {
                        button(("about-credit-link", index), label, palette, false)
                            .on_click(move |_, _, cx| cx.open_url(url))
                    }),
                ),
            )
            .child(
                div().child(
                    button(
                        "about-notices",
                        if self.about_notices_open {
                            "Hide license notices"
                        } else {
                            "Show license notices"
                        },
                        palette,
                        false,
                    )
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.about_notices_open = !view.about_notices_open;
                        cx.notify();
                    })),
                ),
            )
            .when(self.about_notices_open, |el| {
                el.children(about::NOTICES.iter().map(|&(name, text)| {
                    settings_row(name).child(div().w_full().min_w_0().text_sm().child(text))
                }))
            })
    }

    fn appearance_settings(&self, palette: Palette, window: &Window, cx: &Context<Self>) -> Div {
        let prefs = &self.preferences;
        let themes = segments(palette).children(
            [
                (Theme::System, "System"),
                (Theme::Light, "Yard · light"),
                (Theme::Dark, "Depot · dark"),
            ]
            .into_iter()
            .enumerate()
            .map(|(i, (theme, label))| {
                segment(("theme", i), label, theme == prefs.theme, palette).on_click(cx.listener(
                    move |view, _, _, cx| {
                        view.preferences.theme = theme;
                        view.save_preferences(cx);
                    },
                ))
            }),
        );
        let palettes =
            div()
                .grid()
                .grid_cols(if settings_form_width(window) >= px(620.) {
                    4
                } else {
                    2
                })
                .gap_2()
                .children(
                    [
                        (Accent::Signal, "Signal", "Hi-vis lime · default"),
                        (Accent::Tide, "Tide", "Cool cyan"),
                        (Accent::Flare, "Flare", "Warm orange"),
                        (Accent::Iris, "Iris", "Soft violet"),
                    ]
                    .into_iter()
                    .enumerate()
                    .map(|(i, (accent, label, description))| {
                        let swatch = Palette::new(window.appearance(), prefs.theme, accent);
                        control(("accent", i), palette)
                            .rounded(px(14.))
                            .min_w_0()
                            .flex_col()
                            .items_start()
                            .p_3()
                            .gap_2()
                            .text_xs()
                            .bg(if accent == prefs.accent {
                                swatch.select
                            } else {
                                palette.chrome
                            })
                            .child(div().flex().w_full().gap(px(2.)).children((0..10).map(
                                |piece| {
                                    div().flex_1().h(px(10.)).rounded(px(2.)).bg(
                                        if [0b0110100000, 0b0010011000, 0b1011000000, 0b1000010010]
                                            [i]
                                            & (1 << piece)
                                            != 0
                                        {
                                            palette.field
                                        } else {
                                            swatch.accent
                                        },
                                    )
                                },
                            )))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .font_weight(FontWeight::BOLD)
                                    .child(div().size(px(11.)).rounded(px(3.)).bg(swatch.accent))
                                    .child(label),
                            )
                            .child(quiet(description, palette))
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.preferences.accent = accent;
                                view.save_preferences(cx);
                            }))
                    }),
                );
        let spacing = segments(palette).children(
            [(false, "Roomy"), (true, "Compact")]
                .into_iter()
                .enumerate()
                .map(|(i, (compact, label))| {
                    segment(("row-spacing", i), label, false, palette)
                        .when(prefs.compact == compact, |el| {
                            el.bg(palette.field)
                                .text_color(palette.ink)
                                .font_weight(FontWeight::BOLD)
                        })
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.preferences.compact = compact;
                            view.save_preferences(cx);
                        }))
                }),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(if narrow_settings(window) { 12. } else { 24. }))
            .child(
                settings_card(palette)
                    .child(settings_heading("monitor", "Mode", palette))
                    .child(themes),
            )
            .child(
                settings_card(palette)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(settings_heading("palette", "Accent", palette))
                            .child(quiet(
                                "Used for primary actions and keyboard focus.",
                                palette,
                            )),
                    )
                    .child(palettes),
            )
            .child(
                div()
                    .grid()
                    .grid_cols(if settings_form_width(window) >= px(560.) {
                        2
                    } else {
                        1
                    })
                    .gap(px(if narrow_settings(window) { 12. } else { 24. }))
                    .child(
                        settings_card(palette)
                            .child(settings_heading("list-minus", "Row spacing", palette))
                            .child(spacing)
                            .child(quiet(
                                "Compact fits more transfers in the library.",
                                palette,
                            )),
                    )
                    .child(
                        settings_card(palette)
                            .child(
                                settings_switch(
                                    "settings-motion",
                                    "Reduce motion",
                                    prefs.reduce_motion,
                                    palette,
                                )
                                .on_click(cx.listener(
                                    |view, _, _, cx| {
                                        view.preferences.reduce_motion =
                                            !view.preferences.reduce_motion;
                                        view.save_preferences(cx);
                                    },
                                )),
                            )
                            .child(quiet(
                                "Reduces motion in progress strips and live graphs.",
                                palette,
                            )),
                    ),
            )
            .child(
                settings_card(palette).child(
                    settings_switch(
                        "settings-focus",
                        "Collapse sidebar",
                        prefs.collapsed,
                        palette,
                    )
                    .on_click(cx.listener(|view, _, _, cx| view.toggle_sidebar(cx))),
                ),
            )
    }

    fn download_settings(&self, palette: Palette, window: &Window, cx: &Context<Self>) -> Div {
        let prefs = &self.preferences;
        let folder = prefs.download_folder();
        let edited_folder = self.default_folder_field.read(cx).text.as_str()
            != folder.as_deref().and_then(Path::to_str).unwrap_or_default();
        let can_save =
            edited_folder && absolute_folder(&self.default_folder_field.read(cx).text).is_some();
        let narrow = window.viewport_size().width < px(880.);
        let folder_controls = Palette {
            interactive: palette.interactive && !self.folder_saving,
            ..palette
        };
        settings_card(palette)
            .child(settings_heading(
                "folder-open",
                "Default save folder",
                palette,
            ))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .when(narrow, |el| el.flex_col())
                    .child(
                        self.input(
                            "default-folder-frame",
                            &self.default_folder_field,
                            palette,
                            !folder_controls.interactive,
                            window,
                            cx,
                        )
                        .flex_1()
                        .min_w_0()
                        .font_family(MONO_FONT)
                        .rounded(px(12.)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .gap_2()
                            .child(
                                button(
                                    "default-folder",
                                    icon_label("folder-open", "Browse…", palette.ink),
                                    folder_controls,
                                    false,
                                )
                                .when(narrow, |el| el.flex_1())
                                .on_click(cx.listener(
                                    |view, _, window, cx| {
                                        if !view.folder_saving {
                                            view.pick_path(Picker::DefaultFolder, window, cx);
                                        }
                                    },
                                )),
                            )
                            .child(
                                button(
                                    "apply-default-folder",
                                    "Save Folder",
                                    Palette {
                                        interactive: folder_controls.interactive && can_save,
                                        ..palette
                                    },
                                    can_save,
                                )
                                .when(narrow, |el| el.flex_1())
                                .on_click(cx.listener(
                                    |view, _, _, cx| {
                                        let folder = absolute_folder(
                                            &view.default_folder_field.read(cx).text,
                                        );
                                        if let Some(folder) = folder {
                                            view.save_default_folder(Some(folder), cx);
                                        } else {
                                            view.folder_error = Some(
                                                "Choose a folder or enter an absolute path".into(),
                                            );
                                            cx.notify();
                                        }
                                    },
                                )),
                            ),
                    ),
            )
            .when_some(self.default_folder_space.result.as_ref(), |el, result| {
                el.child(quiet(
                    match result {
                        Ok(bytes) => format!(
                            "{} available on this volume",
                            quantity(i64::try_from(*bytes).unwrap_or(i64::MAX))
                        ),
                        Err(_) => "Free space unavailable for this folder".into(),
                    },
                    palette,
                ))
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(quiet("Choose a different folder for any torrent.", palette))
                    .when(prefs.default_folder.is_some(), |el| {
                        el.child(
                            button(
                                "reset-default-folder",
                                "Use Downloads",
                                folder_controls,
                                false,
                            )
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.save_default_folder(None, cx);
                            })),
                        )
                    }),
            )
            .when_some(self.folder_error.as_ref(), |el, error| {
                el.child(quiet(error.clone(), palette).text_color(palette.danger))
            })
    }

    fn magnet_settings(&self, palette: Palette, narrow: bool, cx: &Context<Self>) -> Div {
        let prefs = &self.preferences;
        let options = || {
            if narrow {
                segments(palette)
            } else {
                div().flex().gap_2()
            }
        };
        let option = move |id, label, description, selected| {
            if narrow {
                segment(id, label, selected, palette)
            } else {
                control(id, palette)
                    .flex_1()
                    .min_w_0()
                    .rounded(px(14.))
                    .items_start()
                    .gap_2()
                    .p_3()
                    .bg(if selected {
                        palette.select
                    } else {
                        palette.paper
                    })
                    .child(
                        div()
                            .mt_1()
                            .flex_none()
                            .size(px(15.))
                            .rounded_full()
                            .bg(if selected {
                                palette.accent
                            } else {
                                palette.unticked()
                            })
                            .when(selected, |el| {
                                el.flex()
                                    .items_center()
                                    .justify_center()
                                    .child(div().size(px(6.)).rounded_full().bg(palette.on_accent))
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .child(label)
                            .child(quiet(description, palette).font_weight(FontWeight::NORMAL)),
                    )
            }
        };
        settings_card(palette)
            .child(settings_heading("magnet", "When you add a magnet", palette))
            .child(settings_caption("BEFORE ADDING", palette))
            .child(
                options().children(
                    [
                        (
                            false,
                            "Review files",
                            "Get the file list first, then choose files and folder.",
                        ),
                        (
                            true,
                            "Skip file review",
                            "Add right away with every file selected.",
                        ),
                    ]
                    .into_iter()
                    .enumerate()
                    .map(|(i, (immediate, label, description))| {
                        option(
                            ("magnet-default", i),
                            label,
                            description,
                            prefs.start_immediately == immediate,
                        )
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.preferences.start_immediately = immediate;
                            view.save_preferences(cx);
                        }))
                    }),
                ),
            )
            .child(settings_caption("AFTER ADDING", palette))
            .child(
                options().children(
                    [
                        (
                            false,
                            "Start downloading",
                            "Transfers begin as soon as they’re added.",
                        ),
                        (
                            true,
                            "Keep paused",
                            "Also used by watched folders, RSS and LAN adds.",
                        ),
                    ]
                    .map(|(paused, label, description)| {
                        option(
                            ("default-paused", usize::from(paused)),
                            label,
                            description,
                            prefs.start_paused == paused,
                        )
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.preferences.start_paused = paused;
                            view.save_preferences(cx);
                        }))
                    }),
                ),
            )
    }

    fn settings_fields(
        &self,
        form: SettingsForm,
        fields: &[usize],
        columns: u16,
        palette: Palette,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let Some(editor) = &self.settings_forms[form as usize] else {
            return div();
        };
        div()
            .grid()
            .grid_cols(columns)
            .gap_3()
            .children(fields.iter().map(|&index| {
                let (label, field) = &editor.fields[index];
                div()
                    .flex()
                    .flex_col()
                    .justify_end()
                    .gap_1()
                    .min_w_0()
                    .text_size(px(13.))
                    .child(div().line_height(px(18.)).child(*label))
                    .child(
                        self.input(
                            ("settings-input", form as usize * 8 + index),
                            field,
                            palette,
                            editor.busy() || !palette.interactive,
                            window,
                            cx,
                        )
                        .rounded(px(12.))
                        .font_family(MONO_FONT),
                    )
            }))
    }

    fn settings_save(
        &self,
        form: SettingsForm,
        label: &'static str,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let saving = self.settings_forms[form as usize]
            .as_ref()
            .is_some_and(|form| form.saving);
        let enabled = palette.interactive
            && self.settings_forms[form as usize]
                .as_ref()
                .is_some_and(|form| !form.busy())
            && !self.settings_forms.iter().flatten().any(|form| form.saving);
        button(
            ("settings-save", form as usize),
            if saving { "Saving…" } else { label },
            Palette {
                interactive: enabled,
                ..palette
            },
            true,
        )
        .when(enabled, |el| {
            el.on_click(cx.listener(move |view, _, _, cx| {
                if !view.settings_forms.iter().flatten().any(|form| form.saving)
                    && let Some(editor) = view.settings_forms[form as usize]
                        .as_mut()
                        .filter(|editor| !editor.busy())
                {
                    editor.save(&view.commands, cx);
                }
            }))
        })
    }

    fn settings_form_error(&self, form: SettingsForm, palette: Palette) -> Option<Div> {
        self.settings_forms[form as usize]
            .as_ref()
            .and_then(|editor| editor.error.clone())
            .map(|error| quiet(error, palette).text_color(palette.danger))
    }

    fn transfer_limits(&self, palette: Palette, window: &Window, cx: &Context<Self>) -> Div {
        let columns = if settings_form_width(window) >= px(740.) {
            5
        } else {
            2
        };
        settings_card(palette)
            .child(settings_heading("tuning-2", "Transfer limits", palette))
            .child(self.settings_fields(
                SettingsForm::Limits,
                &[2, 3, 0, 1, 4],
                columns,
                palette,
                window,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(quiet(
                        "Enter 0 for unlimited, or to turn off the ratio goal.",
                        palette,
                    ))
                    .child(self.settings_save(SettingsForm::Limits, "Save limits", palette, cx)),
            )
            .children(self.settings_form_error(SettingsForm::Limits, palette))
    }

    fn network_settings(&self, palette: Palette, window: &Window, cx: &Context<Self>) -> Div {
        let saved = &self.management.network;
        let active = &self.management.active_network;
        let suspended = self.management.network_restart_required;
        let form = SettingsForm::Route;
        let editor = self.settings_forms[form as usize].as_ref();
        let route = match editor.map(|editor| &editor.target) {
            Some(EditTarget::Network(route)) => *route,
            _ => NetworkRoute::from_settings(saved),
        };
        let busy = editor.is_none_or(Editor::busy);
        div().flex().flex_col().gap(px(20.))
            .child(quiet("How Fero reaches peers, trackers and feeds, and whether a browser on your network can control it.", palette).max_w(px(540.)))
            .when(suspended || saved != active, |el| el.child(
                div().flex().flex_col().gap_2().rounded(px(16.)).p_4().bg(palette.tile_colors[2].0)
                    .child(icon_label("clock-circle", "Restart Fero to apply saved network settings", palette.ink).font_weight(FontWeight::BOLD))
                    .child(quiet(format!("Saved {} · Active at startup {}. {}", network_route_text(saved), network_route_text(active), if suspended { "Transfers stay paused until you restart." } else { "Restart to apply the saved values." }), palette))
                    .child(div().child(button("restart-fero", "Restart Fero", palette, true)
                        .on_click(|_, window, cx| window.dispatch_action(Box::new(crate::RestartFero), cx))))))
            .child(div().flex().flex_col().gap_3().pt_3()
                .child(settings_heading("global", "Connection route", palette))
                .child(segments(palette).max_w(px(300.)).children(
                    [NetworkRoute::Direct, NetworkRoute::Socks5, NetworkRoute::Vpn].into_iter().enumerate().map(|(i, option)| {
                        segment(("network-route", i), option.label(), route == option, Palette { interactive: palette.interactive && !busy, ..palette })
                            .when(!busy, |el| el.on_click(cx.listener(move |view, _, _, cx| {
                                if let Some(editor) = view.settings_forms[form as usize].as_mut().filter(|editor| !editor.busy()) {
                                    editor.target = EditTarget::Network(option);
                                    editor.dns_menu = false;
                                    editor.error = None;
                                    cx.notify();
                                }
                            })))
                    })))
                .when(route == NetworkRoute::Socks5, |el| el
                    .child(self.settings_fields(form, &[2], 1, palette, window, cx)))
                .when(route == NetworkRoute::Vpn, |el| el
                    .child(self.settings_fields(form, &[3], 1, palette, window, cx))
                    .child(self.network_choice(NetworkChoice::Vpn, palette, cx))
                    .children(editor.map(|editor| self.vpn_dns_settings(editor, palette, window, cx))))
                .child(self.settings_fields(form, &[0, 1], 2, palette, window, cx))
                .when_some(self.management.network_problem.as_ref(), |el, error| el.child(quiet(error.clone(), palette).text_color(palette.danger)))
                .child(div().flex().flex_wrap().items_center().justify_between().gap_2()
                    .child(quiet("Fero pauses transfers instead of falling back if the selected route becomes unavailable. Port 0 is automatic.", palette).max_w_full())
                    .child(self.settings_save(form, "Save route", palette, cx)))
                .children(self.settings_form_error(form, palette)))
    }

    fn network_choice(&self, choice: NetworkChoice, palette: Palette, cx: &Context<Self>) -> Div {
        let (form, index) = choice.field();
        let Some(editor) = &self.settings_forms[form as usize] else {
            return div();
        };
        let label = match choice {
            NetworkChoice::Vpn => "Choose an interface…",
            NetworkChoice::Lan => "Choose a LAN address…",
        };
        let control_id = match choice {
            NetworkChoice::Vpn => "vpn-interfaces",
            NetworkChoice::Lan => "lan-addresses",
        };
        let active = editor.fields[index].1.read(cx).text.trim();
        let mut options = BTreeMap::<String, (&str, bool)>::new();
        if let Some(Ok(interfaces)) = &self.network_interfaces {
            for interface in interfaces {
                let (key, name) = match choice {
                    NetworkChoice::Vpn => (interface.id.as_str(), interface.name.as_str()),
                    NetworkChoice::Lan => {
                        if !interface.address.parse().is_ok_and(crate::web::is_lan_ip) {
                            continue;
                        }
                        (interface.address.as_str(), interface.name.as_str())
                    }
                };
                let (_, connected) = options.entry(key.to_owned()).or_insert((name, false));
                *connected |= interface.connected;
            }
        }
        let status = options.get(active).map(|(name, connected)| {
            if *name == active {
                if *connected {
                    "Connected".into()
                } else {
                    "Disconnected".into()
                }
            } else {
                format!(
                    "{} · {}",
                    name,
                    if *connected {
                        "Connected"
                    } else {
                        "Disconnected"
                    }
                )
            }
        });
        let open = self.network_choices_open == Some(choice);
        let controls = Palette {
            interactive: palette.interactive && !editor.busy(),
            ..palette
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        button(control_id, label, controls, open)
                            .child(icon("alt-arrow-down", palette.quiet, 14.))
                            .when(controls.interactive, |el| {
                                el.on_click(cx.listener(move |view, _, _, cx| {
                                    view.network_choices_open = (!open).then_some(choice);
                                    cx.notify();
                                }))
                            }),
                    )
                    .when_some(status, |el, status| el.child(quiet(status, palette)))
                    .when(
                        !active.is_empty()
                            && !options.contains_key(active)
                            && matches!(self.network_interfaces, Some(Ok(_))),
                        |el| el.child(quiet("Unavailable", palette).text_color(palette.danger)),
                    ),
            )
            .when(open, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .items_start()
                        .when(options.is_empty(), |el| {
                            el.child(quiet(
                                match &self.network_interfaces {
                                    Some(Ok(_)) => "No matching interfaces found",
                                    Some(Err(_)) => {
                                        "Couldn’t discover interfaces. Enter a value manually."
                                    }
                                    None => "Discovering interfaces…",
                                },
                                palette,
                            ))
                        })
                        .children(options.into_iter().enumerate().map(
                            move |(row, (value, (name, connected)))| {
                                let label = if choice == NetworkChoice::Vpn {
                                    format!(
                                        "{name} · {}",
                                        if connected {
                                            "Connected"
                                        } else {
                                            "Disconnected"
                                        }
                                    )
                                } else {
                                    format!(
                                        "{name} · {value} · {}",
                                        if connected {
                                            "Connected"
                                        } else {
                                            "Disconnected"
                                        }
                                    )
                                };
                                button(
                                    (control_id, row),
                                    div().min_w_0().truncate().child(label.clone()),
                                    controls,
                                    false,
                                )
                                .max_w_full()
                                .min_w_0()
                                .tooltip(make_tooltip(label, palette))
                                .when(active == value, |el| el.bg(palette.select))
                                .when(controls.interactive, |el| {
                                    el.on_click(cx.listener(move |view, _, _, cx| {
                                        if let Some(editor) = view.settings_forms[form as usize]
                                            .as_mut()
                                            .filter(|editor| !editor.busy())
                                        {
                                            editor.fields[index].1.update(cx, |field, cx| {
                                                field.set(value.clone(), cx)
                                            });
                                            editor.error = None;
                                            view.network_choices_open = None;
                                            cx.notify();
                                        }
                                    }))
                                })
                            },
                        )),
                )
            })
    }

    fn vpn_dns_settings(
        &self,
        editor: &Editor,
        palette: Palette,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let controls = Palette {
            interactive: palette.interactive && !editor.busy(),
            ..palette
        };
        let selected = DnsPreset::OPTIONS
            .iter()
            .find(|(preset, _)| *preset == editor.dns_preset)
            .map_or("Custom…", |(_, label)| *label);
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(quiet("DNS server", palette))
            .child(
                div().child(
                    button("vpn-dns-presets", selected, controls, false)
                        .justify_between()
                        .child(icon("alt-arrow-down", palette.quiet, 16.))
                        .when(controls.interactive, |el| {
                            el.on_click(cx.listener(|view, _, _, cx| {
                                if let Some(editor) =
                                    &mut view.settings_forms[SettingsForm::Route as usize]
                                {
                                    editor.dns_menu = !editor.dns_menu;
                                    cx.notify();
                                }
                            }))
                        }),
                ),
            )
            .when(editor.dns_menu && controls.interactive, |el| {
                el.child(
                    div().flex().flex_col().gap_1().items_start().children(
                        DnsPreset::OPTIONS.into_iter().enumerate().map(
                            |(index, (preset, label))| {
                                quiet_button(("vpn-dns-preset", index), label, controls)
                                    .when(editor.dns_preset == preset, |el| el.bg(palette.select))
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        if let Some(editor) =
                                            &mut view.settings_forms[SettingsForm::Route as usize]
                                        {
                                            editor.dns_preset = preset;
                                            editor.dns_menu = false;
                                            editor.error = None;
                                            cx.notify();
                                        }
                                    }))
                            },
                        ),
                    ),
                )
            })
            .when(editor.dns_preset == DnsPreset::Custom, |el| {
                el.child(self.settings_fields(SettingsForm::Route, &[4], 1, palette, window, cx))
            })
    }

    fn watched_folders(&self, palette: Palette, cx: &Context<Self>) -> Div {
        settings_card(palette)
            .child(div().flex().flex_wrap().items_center().justify_between().gap_2()
                .child(settings_heading("folder-open", "Watched folders", palette))
                .when(self.management_loaded, |el| el.child(button("choose-watch-folders", if self.management.watch_folders.is_empty() { "Add folder…" } else { "Change folders…" }, palette, false)
                    .on_click(cx.listener(|view, _, window, cx| view.pick_path(Picker::WatchFolders, window, cx))))))
                            .child(quiet(
                                "Fero imports torrent files into your default save folder and follows your start-paused setting.",
                                palette,
                            ))
                            .children(self.management.watch_folders.iter().map(|path| {
                                let history = self.management.watch_history.get(path);
                                let imported = history.map_or(0, |history| history.imported);
                                let last = history
                                    .and_then(|history| chrono::DateTime::from_timestamp(history.last_import, 0))
                                    .map(|time| time.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string());
                                div().flex().flex_col().gap_1().rounded(px(12.)).bg(palette.paper).px_3().py_2()
                                    .child(div().flex().items_center().gap_2()
                                        .child(icon("folder-open", palette.quiet, 15.))
                                        .child(div().font_family(MONO_FONT).text_sm().min_w_0().truncate().child(path.display().to_string())))
                                    .child(quiet(match last {
                                        Some(last) => format!("{imported} imported · Last import {last}"),
                                        None => "0 imported".into(),
                                    }, palette))
                                    .when_some(self.management.watch_errors.get(path), |el, error| {
                                        el.child(quiet(error.clone(), palette).text_color(palette.danger))
                                    })
                            }))
                            .when_some(self.management.watch_problem.as_ref().filter(|_| self.management.watch_errors.is_empty()), |el, error| {
                                el.child(quiet(error.clone(), palette).text_color(palette.danger))
                            })
                             .when(self.management_loaded && !self.management.watch_folders.is_empty(), |el| {
                                 el.child(
                                     div().flex().justify_end().child(
                                            button("clear-watch-folders", "Clear Watch Folders", palette, false)
                                                .on_click(cx.listener(|view, _, _, cx| {
                                                    view.send(Command::SaveWatchFolders(Vec::new()), cx);
                                                })),
                                         ),
                                )
                            })
    }

    fn import_settings(&self, palette: Palette, window: &Window, cx: &Context<Self>) -> Div {
        let controls = Palette {
            interactive: palette.interactive && !self.migration_importing,
            ..palette
        };
        let steps = |active| {
            div().flex().flex_wrap().gap_2().children(
                ["1 Choose", "2 Review", "3 Import"]
                    .into_iter()
                    .enumerate()
                    .map(|(index, label)| {
                        div()
                            .rounded_full()
                            .px_3()
                            .py_2()
                            .text_size(px(13.))
                            .bg(if index == active {
                                palette.accent
                            } else {
                                palette.rail
                            })
                            .text_color(if index == active {
                                palette.on_accent
                            } else {
                                palette.quiet
                            })
                            .child(label)
                    }),
            )
        };
        let Some(preview) = &self.migration else {
            return settings_card(palette)
                .child(settings_heading("import", "Bring over a qBittorrent library", palette))
                .child(steps(0))
                .child(quiet("Choose a profile folder containing torrents.db or a BT_backup directory. Fero imports selected transfers paused and checks existing files.", palette))
                .child(div().child(button("choose-qbit-profile", "Choose qBittorrent Profile…", controls, true)
                    .on_click(cx.listener(|view, _, window, cx| view.pick_path(Picker::QbitProfile, window, cx)))));
        };
        let wide = window.viewport_size().width >= px(880.);
        let selected = self.migration_selected.len();
        let can_import = controls.interactive && selected != 0;
        let duplicates = preview.items.iter().filter(|item| item.duplicate).count();
        let problems = preview
            .items
            .iter()
            .enumerate()
            .filter(|(index, item)| {
                import_has_problem(
                    item,
                    import_destination_status(
                        item,
                        self.migration_invalid.contains(index),
                        self.migration_status.get(index).copied(),
                    ),
                )
            })
            .count();
        let visible = import_visible_rows(
            &preview.items,
            &self.migration_invalid,
            &self.migration_status,
            self.migration_problems_only,
        );
        if self.migration_list.item_count() != visible.len() {
            self.migration_list.reset(visible.len());
        }
        let list_height = (window.viewport_size().height * 0.50)
            .min(px(if wide { 88. } else { 176. }) * visible.len() as f32);
        let view = cx.entity().downgrade();
        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(settings_caption("SETTINGS · IMPORT LIBRARY", palette))
                            .child(self.heading(
                                "Bring over a qBittorrent library",
                                if wide { 32. } else { 24. },
                            )),
                    )
                    .child(steps(if self.migration_importing { 2 } else { 1 })),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .when_some(preview.items.first(), |el, item| {
                        el.child(
                            div()
                                .max_w_full()
                                .truncate()
                                .rounded(px(12.))
                                .bg(palette.rail)
                                .px_3()
                                .py_2()
                                .text_xs()
                                .font_family(MONO_FONT)
                                .child(format!("{} · read-only", item.source.display())),
                        )
                    })
                    .children(
                        [
                            (format!("{} found", preview.items.len()), palette.ink),
                            (
                                format!("{duplicates} already in Fero · skipped"),
                                palette.seed,
                            ),
                            (format!("{problems} with problems"), palette.danger),
                        ]
                        .map(|(label, color)| {
                            div()
                                .rounded_full()
                                .px_3()
                                .py_2()
                                .bg(palette.rail)
                                .text_xs()
                                .text_color(color)
                                .child(label)
                        }),
                    )
                    .child(
                        checkbox(
                            "migration-problems-only",
                            "Show problems only",
                            self.migration_problems_only,
                            controls,
                        )
                        .when(controls.interactive, |el| {
                            el.on_click(cx.listener(|view, _, _, cx| {
                                view.migration_problems_only = !view.migration_problems_only;
                                view.migration_list.reset(0);
                                cx.notify();
                            }))
                        }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded(px(20.))
                    .overflow_hidden()
                    .bg(palette.rail)
                    .when(wide, |el| {
                        el.child(
                            div()
                                .flex()
                                .gap_3()
                                .px_3()
                                .py_3()
                                .child(
                                    settings_caption("NAME", palette)
                                        .flex_1()
                                        .min_w_0()
                                        .pl(px(36.)),
                                )
                                .child(
                                    settings_caption("CATEGORY", palette)
                                        .w(relative(0.14))
                                        .flex_none(),
                                )
                                .child(
                                    settings_caption("DESTINATION", palette)
                                        .w(relative(0.30))
                                        .flex_none(),
                                )
                                .child(
                                    settings_caption("STATUS", palette)
                                        .w(relative(0.23))
                                        .flex_none(),
                                ),
                        )
                    })
                    .when(visible.is_empty(), |el| {
                        el.child(
                            quiet(
                                if self.migration_problems_only {
                                    "No transfers with problems."
                                } else {
                                    "No transfers found."
                                },
                                palette,
                            )
                            .p_3(),
                        )
                    })
                    .when(!visible.is_empty(), |el| {
                        el.child(
                            gpui::list(
                                self.migration_list.clone(),
                                move |position, window, app| {
                                    view.update(app, |view, cx| {
                                        let index = visible[position];
                                        if !view.migration_destinations.contains_key(&index) {
                                            let initial = view
                                                .migration
                                                .as_ref()
                                                .expect("import preview")
                                                .items[index]
                                                .destination
                                                .to_string_lossy()
                                                .into_owned();
                                            let field = cx.new(|cx| {
                                                let mut field =
                                                    TextField::new("Save folder", false, cx);
                                                field.set(initial.clone(), cx);
                                                field
                                            });
                                            let mut previous = PathBuf::from(initial.trim());
                                            cx.observe(&field, move |view, field, cx| {
                                                if view.migration_destinations.get(&index)
                                                    != Some(&field)
                                                {
                                                    return;
                                                }
                                                let path =
                                                    PathBuf::from(field.read(cx).text.trim());
                                                if path != previous {
                                                    previous = path.clone();
                                                    view.send(
                                                        Command::CheckMigrationDestination(
                                                            view.migration_revision,
                                                            index,
                                                            path,
                                                        ),
                                                        cx,
                                                    );
                                                }
                                            })
                                            .detach();
                                            view.migration_destinations.insert(index, field);
                                        }
                                        let item =
                                            &view.migration.as_ref().expect("import preview").items
                                                [index];
                                        view.import_row(index, item, wide, controls, window, cx)
                                            .into_any_element()
                                    })
                                    .unwrap_or_else(|_| div().into_any_element())
                                },
                            )
                            .w_full()
                            .h(list_height),
                        )
                    }),
            )
            .when(!self.migration_invalid.is_empty(), |el| {
                el.child(
                    quiet(
                        "Correct or skip the marked destinations to continue.",
                        palette,
                    )
                    .text_color(palette.danger),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(quiet(
                        "Everything imports paused. Fero checks existing data before you resume.",
                        palette,
                    ))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(button("import-back", "← Back", controls, false).on_click(
                                cx.listener(|view, _, _, cx| {
                                    view.migration = None;
                                    view.migration_selected.clear();
                                    view.migration_destinations.clear();
                                    view.migration_invalid.clear();
                                    view.settings_scroll.set_offset(Point::default());
                                    cx.notify();
                                }),
                            ))
                            .child(
                                button(
                                    "import-qbit",
                                    if self.migration_importing {
                                        "Importing…".into()
                                    } else {
                                        format!(
                                            "Import {selected} {}",
                                            if selected == 1 {
                                                "transfer"
                                            } else {
                                                "transfers"
                                            }
                                        )
                                    },
                                    Palette {
                                        interactive: can_import,
                                        ..palette
                                    },
                                    can_import,
                                )
                                .when(can_import, |el| {
                                    el.on_click(
                                        cx.listener(|view, _, _, cx| view.import_selected(cx)),
                                    )
                                }),
                            ),
                    ),
            )
    }

    fn import_row(
        &self,
        index: usize,
        item: &fero::MigrationItem,
        wide: bool,
        palette: Palette,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let destination = &self.migration_destinations[&index];
        let destination_status = import_destination_status(
            item,
            self.migration_invalid.contains(&index),
            self.migration_status.get(&index).copied(),
        );
        let (status, status_color) = if item.duplicate {
            ("Already in Fero · skipped", palette.seed)
        } else if item.bytes.is_empty() {
            ("Torrent file missing", palette.danger)
        } else if destination_status == fero::ImportDestination::Unavailable {
            ("Destination unavailable", palette.danger)
        } else if destination_status == fero::ImportDestination::MissingFiles {
            ("Existing files not found", palette.danger)
        } else {
            ("Ready · will verify", palette.download)
        };
        let available = !item.duplicate && !item.bytes.is_empty();
        let name = item
            .torrent
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        div()
            .flex()
            .w_full()
            .gap_3()
            .px_3()
            .py_2()
            .min_w_0()
            .when(!wide, |el| el.flex_col())
            .when(wide, |el| el.items_center())
            .when(import_has_problem(item, destination_status), |el| {
                el.bg(palette.tile_colors[0].0)
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .flex_1()
                    .when(wide || available, |el| {
                        el.child(
                            div()
                                .w(px(if wide { 28. } else { 142. }))
                                .flex_none()
                                .children(available.then(|| {
                                    checkbox(
                                        ("migration-select", index),
                                        if wide { "" } else { "Import this transfer" },
                                        self.migration_selected.contains(&index),
                                        palette,
                                    )
                                    .when(
                                        palette.interactive,
                                        |el| {
                                            el.on_click(cx.listener(move |view, _, _, cx| {
                                                if !view.migration_selected.remove(&index) {
                                                    view.migration_selected.insert(index);
                                                }
                                                cx.notify();
                                            }))
                                        },
                                    )
                                })),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(div().truncate().child(name))
                            .when(!item.tags.is_empty(), |el| {
                                el.child(
                                    quiet(item.tags.clone(), palette)
                                        .font_family(MONO_FONT)
                                        .truncate(),
                                )
                            }),
                    ),
            )
            .when(wide || !item.category.is_empty(), |el| {
                el.child(
                    quiet(
                        if item.category.is_empty() {
                            "—".into()
                        } else {
                            item.category.clone()
                        },
                        palette,
                    )
                    .when(wide, |el| el.w(relative(0.14)).flex_none())
                    .truncate(),
                )
            })
            .child(
                div()
                    .min_w_0()
                    .when(wide, |el| el.w(relative(0.30)).flex_none())
                    .child(
                        self.input(
                            ("migration-destination", index),
                            destination,
                            palette,
                            !available || !palette.interactive,
                            window,
                            cx,
                        )
                        .rounded(px(10.))
                        .font_family(MONO_FONT),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .when(wide, |el| el.w(relative(0.23)).flex_none())
                    .child(quiet(status, palette).text_color(status_color))
                    .when(available, |el| {
                        el.child(
                            button(
                                ("migration-pick-folder", index),
                                "Choose folder…",
                                palette,
                                false,
                            )
                            .when(palette.interactive, |el| {
                                el.on_click(cx.listener(move |view, _, window, cx| {
                                    view.migration_picker =
                                        Some((index, view.migration_destinations[&index].clone()));
                                    view.pick_path(Picker::MigrationDestination, window, cx);
                                }))
                            }),
                        )
                    }),
            )
    }

    fn import_selected(&mut self, cx: &mut Context<Self>) {
        let mut selected: Vec<_> = self
            .migration_selected
            .iter()
            .map(|&index| {
                let destination = self.migration_destinations.get(&index).map_or_else(
                    || {
                        self.migration.as_ref().expect("import preview").items[index]
                            .destination
                            .clone()
                    },
                    |field| PathBuf::from(field.read(cx).text.trim()),
                );
                (index, destination)
            })
            .collect();
        selected.sort_unstable_by_key(|(index, _)| *index);
        if !self.migration_importing && !selected.is_empty() {
            self.migration_importing = self
                .commands
                .send(Command::ImportMigration(selected))
                .is_ok();
            if !self.migration_importing {
                self.error = Some("Transfer engine is unavailable".into());
            }
            cx.notify();
        }
    }

    fn rss_settings(&self, palette: Palette, window: &Window, cx: &Context<Self>) -> Div {
        let form = SettingsForm::Rss;
        let editor = self.settings_forms[form as usize].as_ref();
        let selected = match editor.map(|editor| &editor.target) {
            Some(EditTarget::Feed(url)) => url.as_str(),
            _ => "",
        };
        let interactive = palette.interactive && editor.is_some_and(|editor| !editor.busy());
        let controls = Palette {
            interactive,
            ..palette
        };
        settings_card(palette)
            .child(settings_heading("rss", "RSS subscriptions", palette))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .children(self.management.subscriptions.iter().enumerate().map(
                        |(index, feed)| {
                            let url = feed.url.clone();
                            button(
                                ("select-feed", index),
                                div().max_w(px(260.)).truncate().child(url.clone()),
                                controls,
                                url == selected,
                            )
                            .on_click(cx.listener(
                                move |view, _, _, cx| {
                                    view.settings_forms[form as usize] =
                                        Some(view.feed_editor(Some(url.clone()), cx));
                                    cx.notify();
                                },
                            ))
                        },
                    ))
                    .child(button("add-feed", "+ Add feed", controls, false).on_click(
                        cx.listener(move |view, _, _, cx| {
                            view.settings_forms[form as usize] = Some(view.feed_editor(None, cx));
                            cx.notify();
                        }),
                    )),
            )
            .child(self.settings_fields(form, &[0], 1, palette, window, cx))
            .child(self.settings_fields(
                form,
                &[1, 2],
                if narrow_settings(window) { 1 } else { 2 },
                palette,
                window,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        button(
                            "feed-preview",
                            if editor.is_some_and(|editor| editor.previewing) {
                                "Fetching…"
                            } else {
                                "Preview Matches"
                            },
                            controls,
                            false,
                        )
                        .on_click(cx.listener(|view, _, _, cx| view.preview_feed(cx))),
                    )
                    .child(self.settings_save(form, "Save feed", palette, cx))
                    .when(!selected.is_empty(), |el| {
                        let url = selected.to_owned();
                        el.child(
                            button("remove-feed", "Remove feed", controls, false).on_click(
                                cx.listener(move |view, _, _, cx| {
                                    view.send(Command::RemoveFeed(url.clone()), cx);
                                    view.settings_forms[form as usize] =
                                        Some(view.feed_editor(None, cx));
                                    cx.notify();
                                }),
                            ),
                        )
                    }),
            )
            .when_some(
                editor.and_then(|editor| editor.preview.as_ref()),
                |el, items| {
                    el.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .rounded(px(14.))
                            .bg(palette.paper)
                            .p_3()
                            .child(settings_caption("PREVIEW MATCHES", palette))
                            .child(quiet(
                                format!(
                                    "{} of {} items match",
                                    items.iter().filter(|item| item.matches).count(),
                                    items.len()
                                ),
                                palette,
                            ))
                            .children(items.iter().take(50).map(|item| {
                                div().text_sm().child(item.title.clone()).child(
                                    quiet(item.reason.clone(), palette)
                                        .when(item.matches, |el| el.text_color(palette.accent_ink)),
                                )
                            }))
                            .when(items.len() > 50, |el| {
                                el.child(quiet("Showing the first 50 items.", palette))
                            }),
                    )
                },
            )
            .children(self.settings_form_error(form, palette))
    }

    fn schedule_settings(&self, palette: Palette, window: &Window, cx: &Context<Self>) -> Div {
        use chrono::Timelike;

        settings_card(palette)
            .child(settings_heading("calendar", "Bandwidth schedule", palette))
            .when_some(self.management.bandwidth_schedule, |el, schedule| {
                let hour =
                    |time: chrono::NaiveTime| time.num_seconds_from_midnight() as f32 / 86_400.;
                let start = hour(schedule.start);
                let end = hour(schedule.end);
                let intervals = if start < end {
                    vec![(start, end)]
                } else {
                    vec![(0., end), (start, 1.)]
                };
                el.child(
                    div()
                        .relative()
                        .h(px(16.))
                        .rounded_full()
                        .overflow_hidden()
                        .bg(palette.paper)
                        .children(intervals.into_iter().map(|(from, until)| {
                            div()
                                .absolute()
                                .h_full()
                                .left(relative(from))
                                .w(relative(until - from))
                                .bg(palette.accent)
                                .overflow_hidden()
                                .child(
                                    gpui::canvas(
                                        |_, _, _| (),
                                        move |bounds, (), window, _| {
                                            for x in (0..f32::from(bounds.size.width) as usize)
                                                .step_by(8)
                                            {
                                                window.paint_quad(gpui::fill(
                                                    gpui::Bounds::new(
                                                        gpui::point(
                                                            bounds.left() + px(x as f32),
                                                            bounds.top(),
                                                        ),
                                                        gpui::size(px(2.), bounds.size.height),
                                                    ),
                                                    palette.select,
                                                ));
                                            }
                                        },
                                    )
                                    .size_full(),
                                )
                        })),
                )
                .child(div().flex().justify_between().children(
                    ["00", "06", "12", "18", "24"].map(|hour| settings_caption(hour, palette)),
                ))
            })
            .child(self.settings_fields(
                SettingsForm::Schedule,
                &[0, 1, 2, 3],
                if settings_form_width(window) >= px(740.) {
                    4
                } else {
                    2
                },
                palette,
                window,
                cx,
            ))
            .child(quiet(
                "Use local times (HH:MM). Overnight windows carry into the next day. Enter 0 for an unlimited cap.",
                palette,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap_2()
                    .child(self.settings_save(SettingsForm::Schedule, "Save schedule", palette, cx))
                    .when(self.management.bandwidth_schedule.is_some(), |el| {
                        el.child(
                            button(
                                "clear-schedule",
                                "Clear schedule",
                                Palette {
                                    interactive: palette.interactive
                                        && !self.settings_forms[SettingsForm::Schedule as usize]
                                            .as_ref()
                                            .is_some_and(Editor::busy),
                                    ..palette
                                },
                                false,
                            )
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.send(Command::ClearSchedule, cx);
                                if let Some(editor) =
                                    &mut view.settings_forms[SettingsForm::Schedule as usize]
                                {
                                    editor.error = None;
                                    for (_, field) in &editor.fields {
                                        field.update(cx, |field, cx| field.set(String::new(), cx));
                                    }
                                }
                            })),
                        )
                    }),
            )
            .children(self.settings_form_error(SettingsForm::Schedule, palette))
    }

    fn startup_settings(&self, palette: Palette, cx: &Context<Self>) -> Div {
        settings_card(palette)
            .child(settings_heading("clock-circle", "Background", palette))
            .child(quiet(
                "Use Fero’s menu-bar or tray icon to reopen the window or quit.",
                palette,
            ))
            .when_some(self.starts_at_login, |el, enabled| {
                el.child(
                    settings_switch("login", "Start at Login", enabled, palette).on_click(
                        cx.listener(move |view, _, _, cx| {
                            view.send(Command::SetStartAtLogin(!enabled), cx)
                        }),
                    ),
                )
            })
    }

    fn lan_settings(&self, palette: Palette, window: &Window, cx: &Context<Self>) -> Div {
        let form = SettingsForm::Lan;
        let editable = palette.interactive
            && self.settings_forms[form as usize]
                .as_ref()
                .is_some_and(|editor| !editor.busy());
        let controls = Palette {
            interactive: editable,
            ..palette
        };
        let has_web = self.web_settings.is_some();
        let enabled = self
            .web_settings
            .as_ref()
            .is_some_and(|settings| settings.enabled);
        let columns = if narrow_settings(window) { 1 } else { 2 };
        div().flex().flex_col().gap_3().pt_3()
            .child(div().flex().items_center().justify_between().gap_2()
                .child(settings_heading("wi-fi-router", "LAN access", palette))
                .child(quiet(if self.web_running { "On" } else if enabled { "Stopped" } else { "Off" }, palette)
                    .when(self.web_running, |el| el.text_color(palette.accent_ink))))
            .child(self.settings_fields(form, &[0, 1], columns, palette, window, cx))
            .child(self.network_choice(NetworkChoice::Lan, palette, cx))
            .child(self.settings_fields(form, &[2, 3], columns, palette, window, cx))
            .when_some(self.web_settings.as_ref().filter(|_| self.web_running), |el, settings| {
                el.child(div().rounded(px(16.)).bg(palette.rail).p_4().flex().flex_col().gap_1()
                    .child(settings_caption("OPEN ON YOUR PHONE", palette))
                    .child(div().font_family(MONO_FONT).text_color(palette.accent_ink).child(format!("https://{}", settings.address)))
                    .child(quiet("Sign in as fero · password shown once", palette)))
            })
            .child(quiet("Use a browser-trusted certificate valid for this IP. Saving generates a new password.", palette))
            .when_some(self.web_password.as_ref(), |el, password| {
                let password = password.clone();
                let copy = password.clone();
                el.child(detail("New password", password, palette))
                    .child(div().child(
                        button("copy-web-password", "Copy Password", palette, false).on_click(
                            cx.listener(move |_, _, _, cx| {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy.clone()))
                            }),
                        ),
                    ))
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        self.settings_save(form, if has_web { "Save & new password" } else { "Enable LAN access" }, palette, cx),
                    )
                    .child(button("revert-web", "Revert", controls, false).on_click(cx.listener(move |view, _, _, cx| {
                        view.settings_forms[form as usize] = Some(view.web_editor(cx));
                        cx.notify();
                    })))
                    .when(has_web, |el| {
                        el.child(button("toggle-web", if enabled { "Disable" } else { "Enable LAN access" }, controls, false).on_click(cx.listener(move |view, _, _, cx| view.send(Command::SetWebEnabled(!enabled), cx))))
                    }),
            )
            .children(self.settings_form_error(form, palette))
    }
}

fn settings_heading(symbol: &'static str, label: &'static str, palette: Palette) -> Div {
    icon_label(symbol, label, palette.ink)
        .text_size(px(17.))
        .font_weight(FontWeight::BOLD)
}

fn settings_card(palette: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .min_w_0()
        .rounded(px(20.))
        .bg(palette.rail)
        .p(px(20.))
}

fn settings_caption(text: &'static str, palette: Palette) -> Div {
    quiet(text, palette).font_family(MONO_FONT)
}

fn segments(palette: Palette) -> Div {
    div()
        .flex()
        .gap_1()
        .p_1()
        .rounded(px(15.))
        .bg(palette.paper)
}

fn segment(
    id: impl Into<ElementId>,
    label: &'static str,
    selected: bool,
    palette: Palette,
) -> Stateful<Div> {
    let interaction = if selected {
        Palette {
            hover: palette.ink,
            ..palette
        }
    } else {
        palette
    };
    control(id, interaction)
        .flex_1()
        .min_w_0()
        .min_h(px(36.))
        .justify_center()
        .text_center()
        .rounded(px(11.))
        .px_1()
        .text_sm()
        .when(selected, |el| {
            el.bg(palette.ink)
                .text_color(palette.paper)
                .font_weight(FontWeight::BOLD)
        })
        .child(label)
}

pub(super) fn settings_switch(
    id: impl Into<ElementId>,
    label: &'static str,
    enabled: bool,
    palette: Palette,
) -> Stateful<Div> {
    control(id, palette)
        .rounded(px(10.))
        .px_2()
        .min_h(px(36.))
        .justify_between()
        .gap_2()
        .font_weight(FontWeight::SEMIBOLD)
        .child(label)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(quiet(if enabled { "On" } else { "Off" }, palette))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .w(px(40.))
                        .h(px(23.))
                        .p(px(3.))
                        .rounded_full()
                        .bg(if enabled {
                            palette.accent
                        } else {
                            palette.unticked()
                        })
                        .when(enabled, |el| el.justify_end())
                        .child(div().size(px(17.)).rounded_full().bg(if enabled {
                            palette.on_accent
                        } else {
                            palette.rail
                        })),
                ),
        )
}

pub(super) fn network_route_text(network: &fero::NetworkSettings) -> String {
    if let Some(proxy) = network.socks5 {
        format!("SOCKS5 · {proxy}")
    } else if !network.vpn_interface.is_empty() {
        let interface = &network.vpn_interface;
        if let Some(dns) = network.vpn_dns {
            format!("VPN · {interface} · DNS {dns}")
        } else {
            format!("VPN · {interface}")
        }
    } else {
        "Direct".into()
    }
}

#[cfg(test)]
#[test]
fn import_problem_filter_keeps_original_row_indices() {
    let ready = fero::MigrationItem {
        source: PathBuf::new(),
        torrent: PathBuf::new(),
        destination: PathBuf::new(),
        category: String::new(),
        tags: String::new(),
        duplicate: false,
        missing: false,
        resume: Vec::new(),
        bytes: vec![1],
    };
    let items = [
        ready.clone(),
        fero::MigrationItem {
            duplicate: true,
            missing: true,
            ..ready.clone()
        },
        fero::MigrationItem {
            bytes: Vec::new(),
            ..ready.clone()
        },
        fero::MigrationItem {
            missing: true,
            ..ready.clone()
        },
        ready,
    ];
    let invalid = HashSet::from([1, 4]);
    assert_eq!(
        import_visible_rows(&items, &invalid, &Default::default(), true),
        [2, 3, 4]
    );
    assert_eq!(
        import_visible_rows(&items, &invalid, &Default::default(), false),
        [0, 1, 2, 3, 4]
    );
}
