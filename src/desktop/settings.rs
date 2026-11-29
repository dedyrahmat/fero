use super::management::{ratio_text, speed_text};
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
            Self::Downloads => "arrow-down",
            Self::Appearance => "list-minus",
            Self::Network => "settings",
            Self::Automation => "clock-circle",
            Self::Import => "folder-open",
            Self::About => "danger-circle",
        }
    }
}

fn narrow_settings(window: &Window) -> bool {
    window.viewport_size().width < px(732.)
}

impl Desktop {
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
        self.settings_section = Some(section);
        self.settings_scroll.set_offset(Point::default());
        window.focus(&self.focus);
        cx.notify();
    }

    pub(super) fn back_from_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if narrow_settings(window) && self.settings_section.take().is_some() {
            self.settings_scroll.set_offset(Point::default());
            window.focus(&self.focus);
            cx.notify();
        } else {
            self.show_settings(false, window, cx);
        }
    }

    fn settings_categories(&self, narrow: bool, palette: Palette, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .children(
                SettingsSection::ALL
                    .into_iter()
                    .enumerate()
                    .map(|(index, section)| {
                        let active = !narrow
                            && self.settings_section.unwrap_or(SettingsSection::Downloads)
                                == section;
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
                            .text_sm()
                            .text_color(color)
                            .child(icon(section.icon(), color, 16.))
                            .child(div().flex_1().min_w_0().child(section.label()))
                            .when(narrow, |el| {
                                el.bg(palette.rail)
                                    .child(div().text_color(palette.quiet).child("›"))
                            })
                            .when(active, |el| {
                                el.bg(palette.ink).font_weight(FontWeight::BOLD)
                            })
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.settings_section = Some(section);
                                view.settings_scroll.set_offset(Point::default());
                                if narrow {
                                    window.focus(&view.focus);
                                }
                                cx.notify();
                            }))
                    }),
            )
    }

    pub(super) fn settings_sidebar(&self, palette: Palette, cx: &Context<Self>) -> Stateful<Div> {
        div()
            .id("settings-sidebar")
            .flex()
            .flex_col()
            .flex_none()
            .min_h_0()
            .w(px(242.))
            .gap_4()
            .px_3()
            .pt(px(25.))
            .pb_4()
            .overflow_y_scroll()
            .bg(palette.paper)
            .child(div().child(self.back_settings_button("Back to Library", palette, cx)))
            .child(div().px_3().child(self.heading("Settings", 24.)))
            .child(self.settings_categories(false, palette, cx))
    }

    fn back_settings_button(
        &self,
        label: &'static str,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        button(
            "settings-back",
            icon_label("arrow-left", label, palette.ink),
            palette,
            false,
        )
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
        let section = if narrow {
            self.settings_section
        } else {
            Some(self.settings_section.unwrap_or(SettingsSection::Downloads))
        };
        let panel = match section {
            Some(SettingsSection::Downloads) => div()
                .flex()
                .flex_col()
                .gap_3()
                .child(self.download_settings(palette, window, cx))
                .child(self.magnet_settings(palette, narrow, cx))
                .child(self.transfer_limits(palette, cx))
                .child(self.schedule_settings(palette, cx)),
            Some(SettingsSection::Appearance) => self.appearance_settings(palette, window, cx),
            Some(SettingsSection::Network) => div()
                .flex()
                .flex_col()
                .gap_3()
                .child(self.network_settings(palette, cx))
                .child(self.lan_settings(palette, cx)),
            Some(SettingsSection::Automation) => div()
                .flex()
                .flex_col()
                .gap_3()
                .child(self.watched_folders(palette, cx))
                .child(self.rss_settings(palette, cx))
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
            .px(px(if narrow { 14. } else { 28. }))
            .pt(px(if narrow { 22. } else { 30. }))
            .pb(px(44.))
            .child(
                div()
                    .w_full()
                    .max_w(px(820.))
                    .mx_auto()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .when(narrow, |el| {
                                let label = if section.is_some() {
                                    "Settings"
                                } else {
                                    "Library"
                                };
                                el.child(self.back_settings_button(label, palette, cx).flex_none())
                            })
                            .child(self.heading(
                                section.map_or("Settings", SettingsSection::label),
                                if narrow {
                                    24.
                                } else {
                                    heading_size(width, 32.)
                                },
                            )),
                    )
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
                (Theme::Light, "Light"),
                (Theme::Dark, "Dark"),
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
                .grid_cols(if narrow_settings(window) { 2 } else { 4 })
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
                            .child(div().flex().w_full().gap(px(2.)).children((0..9).map(
                                |piece| {
                                    div().flex_1().h(px(10.)).rounded(px(2.)).bg(
                                        if matches!(piece, 2 | 5 | 7) {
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
                    segment(("row-spacing", i), label, prefs.compact == compact, palette).on_click(
                        cx.listener(move |view, _, _, cx| {
                            view.preferences.compact = compact;
                            view.save_preferences(cx);
                        }),
                    )
                }),
        );
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                settings_card(palette)
                    .child(self.heading("Mode", 19.))
                    .child(themes),
            )
            .child(
                settings_card(palette)
                    .child(self.heading("Accent", 19.))
                    .child(quiet(
                        "Used for primary actions and keyboard focus.",
                        palette,
                    ))
                    .child(palettes),
            )
            .child(
                div()
                    .grid()
                    .grid_cols(if narrow_settings(window) { 1 } else { 2 })
                    .gap_3()
                    .child(
                        settings_card(palette)
                            .child(self.heading("Row spacing", 19.))
                            .child(spacing),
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
        let folder_controls = Palette {
            interactive: palette.interactive && !self.folder_saving,
            ..palette
        };
        settings_card(palette)
            .child(self.heading("Default save folder", 19.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        quiet(
                            folder.as_ref().map_or_else(
                                || "No folder is set".into(),
                                |folder| format!("Saved folder: {}", folder.display()),
                            ),
                            palette,
                        )
                        .font_family(super::MONO_FONT),
                    )
                    .child(self.input(
                        "default-folder-frame",
                        &self.default_folder_field,
                        palette,
                        !folder_controls.interactive,
                        window,
                        cx,
                    ))
                    .child(quiet(
                        "You can choose a different folder for each torrent.",
                        palette,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                button(
                                    "default-folder",
                                    icon_label("folder-open", "Browse…", palette.ink),
                                    folder_controls,
                                    false,
                                )
                                .on_click(cx.listener(
                                    |view, _, window, cx| {
                                        if !view.folder_saving {
                                            view.pick_path(Picker::DefaultFolder, window, cx);
                                        }
                                    },
                                )),
                            )
                            .when(edited_folder, |el| {
                                el.child(
                                    button(
                                        "apply-default-folder",
                                        "Save Folder",
                                        folder_controls,
                                        true,
                                    )
                                    .on_click(cx.listener(
                                        |view, _, _, cx| {
                                            let folder = absolute_folder(
                                                &view.default_folder_field.read(cx).text,
                                            );
                                            if let Some(folder) = folder {
                                                view.save_default_folder(Some(folder), cx);
                                            } else {
                                                view.folder_error = Some(
                                                    "Choose a folder or enter an absolute path"
                                                        .into(),
                                                );
                                                cx.notify();
                                            }
                                        },
                                    )),
                                )
                            })
                            .when(prefs.default_folder.is_some(), |el| {
                                el.child(
                                    button(
                                        "reset-default-folder",
                                        "Use Downloads",
                                        folder_controls,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        |view, _, _, cx| {
                                            view.save_default_folder(None, cx);
                                        },
                                    )),
                                )
                            }),
                    )
                    .when_some(self.folder_error.as_ref(), |el, error| {
                        el.child(quiet(error.clone(), palette).text_color(palette.danger))
                    }),
            )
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
            .child(self.heading("When you add a magnet", 19.))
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

    fn transfer_limits(&self, palette: Palette, cx: &Context<Self>) -> Div {
        let limits = self.management.limits;
        let count = |value: u32| {
            if value == 0 {
                "Unlimited".into()
            } else {
                value.to_string()
            }
        };
        let cap = |value| {
            if value == 0 {
                "Unlimited".into()
            } else {
                format!("{} KiB/s", speed_text(value))
            }
        };
        settings_card(palette)
            .child(self.heading("Transfer limits", 19.))
            .child(
                div().grid().grid_cols(2).gap_2().children(
                    [
                        ("Download cap", cap(limits.bandwidth.download)),
                        ("Upload cap", cap(limits.bandwidth.upload)),
                        ("Active downloads", count(limits.downloads)),
                        ("Active seeds", count(limits.seeds)),
                        (
                            "Seeding ratio goal",
                            if limits.seed_ratio == 0 {
                                "Off".into()
                            } else {
                                ratio_text(limits.seed_ratio)
                            },
                        ),
                    ]
                    .map(|(label, value)| {
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(quiet(label, palette))
                            .child(
                                field_box(palette)
                                    .font_family(MONO_FONT)
                                    .text_sm()
                                    .child(value),
                            )
                    }),
                ),
            )
            .child(
                div().child(
                    button("edit-limits", "Edit Limits…", palette, false)
                        .on_click(cx.listener(|view, _, window, cx| view.edit_library(window, cx))),
                ),
            )
    }

    fn network_settings(&self, palette: Palette, cx: &Context<Self>) -> Div {
        let saved = &self.management.network;
        let active = &self.management.active_network;
        let suspended = self.management.network_restart_required;
        settings_card(palette)
            .child(self.heading("Connection route", 19.))
            .when(self.management_loaded, |el| {
                el.child(detail("Saved route", network_route_text(saved), palette))
                    .child(detail(
                        "Current route",
                        if suspended {
                            format!("Suspended · {} at startup", network_route_text(active))
                        } else if self.management.network_problem.is_some() {
                            format!("Unavailable · {}", network_route_text(active))
                        } else {
                            network_route_text(active)
                        },
                        palette,
                    ))
                    .child(detail(
                        "Saved listening port",
                        if saved.listen_port == 0 {
                            "Automatic".into()
                        } else {
                            saved.listen_port.to_string()
                        },
                        palette,
                    ))
                    .child(detail(
                        "Saved peer connection limit",
                        saved.connections.to_string(),
                        palette,
                    ))
                    .when(suspended || saved != active, |el| {
                        el.child(
                            div()
                                .rounded(px(12.))
                                .p_3()
                                .bg(palette.tile_colors[0].0)
                                .text_sm()
                                .text_color(palette.danger)
                                .child("Restart Fero to apply saved network settings."),
                        )
                    })
            })
            .child(
                div().child(
                    button(
                        "edit-network",
                        "Edit Network…",
                        Palette {
                            interactive: palette.interactive && self.management_loaded,
                            ..palette
                        },
                        false,
                    )
                    .when(self.management_loaded, |button| {
                        button.on_click(
                            cx.listener(|view, _, window, cx| view.edit_network(window, cx)),
                        )
                    }),
                ),
            )
    }

    fn watched_folders(&self, palette: Palette, cx: &Context<Self>) -> Div {
        settings_card(palette)
            .child(self.heading("Watched folders", 21.))
                            .child(quiet(
                                "Fero imports torrent files into your default save folder and follows your start-paused setting.",
                                palette,
                            ))
                            .children(self.management.watch_folders.iter().map(|path| {
                                field_box(palette).font_family(MONO_FONT).text_sm()
                                    .child(path.display().to_string())
                            }))
                            .when_some(self.management.watch_problem.as_ref(), |el, error| {
                                el.child(quiet(error.clone(), palette).text_color(palette.danger))
                            })
                            .when(self.management_loaded, |el| {
                                el.child(
                                    div().flex().flex_wrap().gap_2().child(
                                        button(
                                            "choose-watch-folders",
                                            if self.management.watch_folders.is_empty() {
                                                "Choose Watch Folders…"
                                            } else {
                                                "Change Watch Folders…"
                                            },
                                            palette,
                                            false,
                                        )
                                            .on_click(cx.listener(|view, _, window, cx| {
                                                view.pick_path(Picker::WatchFolders, window, cx);
                                            })),
                                    )
                                    .when(!self.management.watch_folders.is_empty(), |el| {
                                        el.child(
                                            button("clear-watch-folders", "Clear Watch Folders", palette, false)
                                                .on_click(cx.listener(|view, _, _, cx| {
                                                    view.send(Command::SaveWatchFolders(Vec::new()), cx);
                                                })),
                                        )
                                    }),
                                )
                            })
    }

    fn import_settings(&self, palette: Palette, window: &Window, cx: &Context<Self>) -> Div {
        let controls = Palette {
            interactive: palette.interactive && !self.migration_importing,
            ..palette
        };
        settings_card(palette)
            .child(self.heading("Import from qBittorrent", 21.))
            .child(quiet(
                "Choose a profile folder containing torrents.db or a BT_backup directory. Fero imports selected transfers paused and checks existing files.",
                palette,
            ))
            .child(div().child(
                button("choose-qbit-profile", "Choose qBittorrent Profile…", controls, false)
                    .when(controls.interactive, |el| el.on_click(cx.listener(|view, _, window, cx| {
                        view.pick_path(Picker::QbitProfile, window, cx);
                    }))),
            ))
            .when_some(self.migration.as_ref(), |el, preview| {
                let can_import = controls.interactive && !self.migration_selected.is_empty();
                el.child(self.heading("Review transfers", 18.))
                    .child(field_box(palette).child(quiet(format!(
                        "{} torrents · {} selected · {} duplicates · {} missing paths",
                        preview.items.len(),
                        self.migration_selected.len(),
                        preview.items.iter().filter(|item| item.duplicate).count(),
                        preview.items.iter().filter(|item| item.missing).count(),
                    ), palette)))
                    .child(quiet("Everything imports paused. Fero checks existing data before you resume.", palette))
                    .when(!self.migration_invalid.is_empty(), |el| {
                        el.child(quiet("Correct or skip the marked destinations to continue.", palette).text_color(palette.danger))
                    })
                    .children(preview.items.iter().enumerate().map(|(index, item)| {
                        self.import_row(index, item, controls, window, cx)
                    }))
                    .child(div().child(button(
                        "import-qbit",
                        if self.migration_importing { "Importing…" } else { "Import selected paused" },
                        Palette { interactive: can_import, ..palette },
                        can_import,
                    ).when(can_import, |el| el.on_click(cx.listener(|view, _, _, cx| {
                        view.import_selected(cx);
                    })))))
            })
    }

    fn import_row(
        &self,
        index: usize,
        item: &fero::MigrationItem,
        palette: Palette,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let destination = &self.migration_destinations[&index];
        let invalid = self.migration_invalid.contains(&index);
        let (status, status_color) = if item.duplicate {
            ("Already in Fero · skipped", palette.seed)
        } else if item.bytes.is_empty() {
            ("Torrent file missing", palette.danger)
        } else if invalid {
            ("Destination unavailable", palette.danger)
        } else if item.missing {
            ("Existing files not found", palette.danger)
        } else {
            ("Ready · will verify", palette.download)
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(px(14.))
            .bg(if invalid {
                palette.tile_colors[0].0
            } else {
                palette.chrome
            })
            .child(
                div().text_sm().font_weight(FontWeight::SEMIBOLD).child(
                    item.torrent
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                ),
            )
            .when(!item.category.is_empty(), |el| {
                el.child(quiet(item.category.clone(), palette))
            })
            .when(!item.tags.is_empty(), |el| {
                el.child(quiet(item.tags.clone(), palette))
            })
            .child(quiet(status, palette).text_color(status_color))
            .when(!item.duplicate && !item.bytes.is_empty(), |el| {
                el.child(
                    checkbox(
                        ("migration-select", index),
                        "Import this transfer",
                        self.migration_selected.contains(&index),
                        palette,
                    )
                    .when(palette.interactive, |el| {
                        el.on_click(cx.listener(move |view, _, _, cx| {
                            if !view.migration_selected.remove(&index) {
                                view.migration_selected.insert(index);
                            }
                            view.migration_invalid.remove(&index);
                            cx.notify();
                        }))
                    }),
                )
                .child(self.input(
                    ("migration-destination", index),
                    destination,
                    palette,
                    !palette.interactive,
                    window,
                    cx,
                ))
                .child(
                    div().child(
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
                    ),
                )
                .when(invalid, |el| {
                    el.child(
                        quiet(
                            "Folder unavailable — choose another folder or skip this transfer.",
                            palette,
                        )
                        .text_color(palette.danger),
                    )
                })
            })
    }

    fn import_selected(&mut self, cx: &mut Context<Self>) {
        let mut selected: Vec<_> = self
            .migration_selected
            .iter()
            .map(|&index| {
                let field = self.migration_destinations[&index].read(cx);
                (index, PathBuf::from(field.text.trim()))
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

    fn rss_settings(&self, palette: Palette, cx: &Context<Self>) -> Div {
        settings_card(palette)
            .child(self.heading("RSS subscriptions", 21.))
            .children(
                self.management
                    .subscriptions
                    .iter()
                    .enumerate()
                    .map(|(index, feed)| {
                        let edit = feed.url.clone();
                        let remove = edit.clone();
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .rounded(px(14.))
                            .bg(palette.chrome)
                            .p_3()
                            .child(quiet(feed.url.clone(), palette).font_family(MONO_FONT))
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .child(
                                        button(("edit-feed", index), "Edit…", palette, false)
                                            .on_click(cx.listener(move |view, _, window, cx| {
                                                view.edit_feed(Some(edit.clone()), window, cx)
                                            })),
                                    )
                                    .child(
                                        button(("remove-feed", index), "Remove", palette, false)
                                            .on_click(cx.listener(move |view, _, _, cx| {
                                                view.send(Command::RemoveFeed(remove.clone()), cx)
                                            })),
                                    ),
                            )
                    }),
            )
            .child(
                div().flex().child(
                    button("add-feed", "Add Subscription…", palette, false).on_click(
                        cx.listener(|view, _, window, cx| view.edit_feed(None, window, cx)),
                    ),
                ),
            )
    }

    fn schedule_settings(&self, palette: Palette, cx: &Context<Self>) -> Div {
        use chrono::Timelike;

        settings_card(palette)
            .child(self.heading("Bandwidth schedule", 21.))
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
                        })),
                )
                .child(div().flex().justify_between().children(
                    ["00", "06", "12", "18", "24"].map(|hour| settings_caption(hour, palette)),
                ))
            })
            .child(quiet(
                self.management.bandwidth_schedule.map_or_else(
                    || "Use different speed caps during a daily time window.".into(),
                    |s| {
                        format!(
                            "Daily {}–{} · ↓ {} / ↑ {} KiB/s",
                            s.start.format("%H:%M"),
                            s.end.format("%H:%M"),
                            speed_text(s.bandwidth.download),
                            speed_text(s.bandwidth.upload)
                        )
                    },
                ),
                palette,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        button("edit-schedule", "Edit Schedule…", palette, false).on_click(
                            cx.listener(|view, _, window, cx| view.edit_schedule(window, cx)),
                        ),
                    )
                    .when(self.management.bandwidth_schedule.is_some(), |el| {
                        el.child(
                            button("clear-schedule", "Clear Schedule", palette, false).on_click(
                                cx.listener(|view, _, _, cx| view.send(Command::ClearSchedule, cx)),
                            ),
                        )
                    }),
            )
    }

    fn startup_settings(&self, palette: Palette, cx: &Context<Self>) -> Div {
        settings_card(palette)
            .child(self.heading("Background", 21.))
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

    fn lan_settings(&self, palette: Palette, cx: &Context<Self>) -> Div {
        settings_card(palette)
            .child(self.heading("LAN access", 19.))
            .child(
                quiet(
                    match (&self.web_settings, self.web_running) {
                        (Some(settings), true) => {
                            format!("https://{} · Username fero", settings.address)
                        }
                        (Some(_), false) => "Stopped. Check the address and TLS files.".into(),
                        (None, _) => {
                            "Access Fero over HTTPS from a browser on your local network.".into()
                        }
                    },
                    palette,
                )
                .when(self.web_running, |el| {
                    field_box(palette).child(el.font_family(MONO_FONT))
                }),
            )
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
                        button(
                            "edit-web",
                            if self.web_settings.is_some() {
                                "Edit / Reset Password…"
                            } else {
                                "Enable LAN Access…"
                            },
                            palette,
                            false,
                        )
                        .on_click(cx.listener(|view, _, window, cx| view.edit_web(window, cx))),
                    )
                    .when(self.web_settings.is_some(), |el| {
                        el.child(button("disable-web", "Disable", palette, false).on_click(
                            cx.listener(|view, _, _, cx| view.send(Command::DisableWeb, cx)),
                        ))
                    }),
            )
    }
}

fn settings_card(palette: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .min_w_0()
        .rounded(px(CARD_RADIUS))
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

fn settings_switch(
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

fn network_route_text(network: &fero::NetworkSettings) -> String {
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
