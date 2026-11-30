use super::*;
use crate::ManagementEdit;
use fero::{Bandwidth, LibraryLimits, NetworkSettings, Tracker, TransferOptions};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::rc::Rc;

pub(super) enum EditTarget {
    Library,
    Feed(String),
    Schedule,
    Web,
    Network(NetworkRoute),
    Transfer(i64),
    Tracker(i64, String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NetworkRoute {
    Direct,
    Socks5,
    Vpn,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum DnsPreset {
    Vpn,
    Quad9,
    Cloudflare,
    #[default]
    None,
    Custom,
}

impl DnsPreset {
    pub(super) const OPTIONS: [(Self, &'static str); 5] = [
        (Self::Vpn, "VPN preset · 10.64.0.1"),
        (Self::Quad9, "Quad9 · 9.9.9.9"),
        (Self::Cloudflare, "Cloudflare · 1.1.1.1"),
        (Self::None, "None · numeric peers only"),
        (Self::Custom, "Custom…"),
    ];

    fn from_address(address: Option<SocketAddr>) -> Self {
        [Self::Vpn, Self::Quad9, Self::Cloudflare, Self::None]
            .into_iter()
            .find(|preset| preset.address("").ok() == Some(address))
            .unwrap_or(Self::Custom)
    }

    fn address(self, custom: &str) -> anyhow::Result<Option<SocketAddr>> {
        let ip = match self {
            Self::Vpn => Ipv4Addr::new(10, 64, 0, 1),
            Self::Quad9 => Ipv4Addr::new(9, 9, 9, 9),
            Self::Cloudflare => Ipv4Addr::new(1, 1, 1, 1),
            Self::None => return Ok(None),
            Self::Custom => {
                return custom
                    .parse::<SocketAddr>()
                    .or_else(|_| custom.parse::<IpAddr>().map(|ip| (ip, 53).into()))
                    .map(Some)
                    .map_err(|_| anyhow::anyhow!("Enter a numeric VPN DNS address"));
            }
        };
        Ok(Some((ip, 53).into()))
    }
}

impl NetworkRoute {
    pub(super) fn from_settings(network: &NetworkSettings) -> Self {
        if network.socks5.is_some() {
            Self::Socks5
        } else if !network.vpn_interface.is_empty() {
            Self::Vpn
        } else {
            Self::Direct
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Direct => "Direct",
            Self::Socks5 => "SOCKS5",
            Self::Vpn => "VPN",
        }
    }

    pub(super) fn shows_field(self, index: usize) -> bool {
        match index {
            0 | 1 => true,
            2 => self == Self::Socks5,
            3 | 4 => self == Self::Vpn,
            _ => false,
        }
    }
}

pub(super) struct Editor {
    pub(super) target: EditTarget,
    pub(super) fields: Vec<(&'static str, Entity<TextField>)>,
    pub(super) saving: bool,
    pub(super) previewing: bool,
    pub(super) preview: Option<Vec<fero::FeedDecision>>,
    pub(super) dns_preset: DnsPreset,
    pub(super) dns_menu: bool,
    category_menu: bool,
    pub(super) error: Option<String>,
}

impl Desktop {
    pub(super) fn library_editor(&self, cx: &mut Context<Self>) -> Editor {
        let limits = self.management.limits;
        Editor::new(
            EditTarget::Library,
            [
                (
                    "Active downloads (0 for unlimited)",
                    "0",
                    limits.downloads.to_string(),
                ),
                (
                    "Active seeds (0 for unlimited)",
                    "0",
                    limits.seeds.to_string(),
                ),
                (
                    "Download cap (KiB/s, 0 for unlimited)",
                    "0",
                    speed_text(limits.bandwidth.download),
                ),
                (
                    "Upload cap (KiB/s, 0 for unlimited)",
                    "0",
                    speed_text(limits.bandwidth.upload),
                ),
                (
                    "Seeding ratio goal (0 to disable)",
                    "0",
                    ratio_text(limits.seed_ratio),
                ),
            ],
            cx,
        )
    }

    pub(super) fn feed_editor(&self, url: Option<String>, cx: &mut Context<Self>) -> Editor {
        let subscription = self
            .management
            .subscriptions
            .iter()
            .find(|feed| Some(&feed.url) == url.as_ref());
        Editor::new(
            EditTarget::Feed(url.clone().unwrap_or_default()),
            [
                (
                    "Feed URL",
                    "https://example.com/feed.xml",
                    url.unwrap_or_default(),
                ),
                (
                    "Include any of these terms",
                    "Comma-separated, optional",
                    subscription
                        .map(|feed| feed.include.clone())
                        .unwrap_or_default(),
                ),
                (
                    "Exclude any of these terms",
                    "Comma-separated, optional",
                    subscription
                        .map(|feed| feed.exclude.clone())
                        .unwrap_or_default(),
                ),
            ],
            cx,
        )
    }

    pub(super) fn schedule_editor(&self, cx: &mut Context<Self>) -> Editor {
        let schedule = self.management.bandwidth_schedule;
        Editor::new(
            EditTarget::Schedule,
            [
                (
                    "From (local time)",
                    "22:00",
                    schedule
                        .map(|s| s.start.format("%H:%M").to_string())
                        .unwrap_or_default(),
                ),
                (
                    "Until (local time)",
                    "07:00",
                    schedule
                        .map(|s| s.end.format("%H:%M").to_string())
                        .unwrap_or_default(),
                ),
                (
                    "Download cap (KiB/s, 0 for unlimited)",
                    "0",
                    schedule
                        .map(|s| speed_text(s.bandwidth.download))
                        .unwrap_or_default(),
                ),
                (
                    "Upload cap (KiB/s, 0 for unlimited)",
                    "0",
                    schedule
                        .map(|s| speed_text(s.bandwidth.upload))
                        .unwrap_or_default(),
                ),
            ],
            cx,
        )
    }

    pub(super) fn feed_preview(
        &mut self,
        id: gpui::EntityId,
        result: Result<Vec<fero::FeedDecision>, String>,
    ) {
        if let Some(editor) = self
            .settings_forms
            .iter_mut()
            .flatten()
            .find(|editor| editor.previewing && editor.fields[0].1.entity_id() == id)
        {
            editor.previewing = false;
            match result {
                Ok(items) => editor.preview = Some(items),
                Err(error) => editor.error = Some(error),
            }
        }
    }

    pub(super) fn preview_feed(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self
            .settings_forms
            .iter_mut()
            .flatten()
            .find(|editor| matches!(editor.target, EditTarget::Feed(_)) && !editor.busy())
        else {
            return;
        };
        match editor.subscription(cx) {
            Ok(feed) => {
                editor.previewing = self
                    .commands
                    .send(Command::PreviewFeed(editor.fields[0].1.entity_id(), feed))
                    .is_ok();
                editor.error =
                    (!editor.previewing).then(|| "Transfer engine is unavailable".into());
            }
            Err(error) => editor.error = Some(error.to_string()),
        }
        editor.preview = None;
        cx.notify();
    }

    pub(super) fn web_editor(&self, cx: &mut Context<Self>) -> Editor {
        let settings = self.web_settings.as_ref();
        Editor::new(
            EditTarget::Web,
            [
                (
                    "Address on this computer",
                    "192.168.1.10",
                    settings
                        .map(|s| s.address.ip().to_string())
                        .unwrap_or_default(),
                ),
                (
                    "Port",
                    "8443",
                    settings.map_or_else(|| "8443".into(), |s| s.address.port().to_string()),
                ),
                (
                    "Certificate PEM path",
                    "/path/to/certificate.pem",
                    settings
                        .map(|s| s.certificate.display().to_string())
                        .unwrap_or_default(),
                ),
                (
                    "Private key PEM path",
                    "/path/to/key.pem",
                    settings
                        .map(|s| s.private_key.display().to_string())
                        .unwrap_or_default(),
                ),
            ],
            cx,
        )
    }

    pub(super) fn edit_transfer(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let options = self
            .management
            .options
            .get(&id)
            .cloned()
            .unwrap_or_default();
        self.open_editor(
            EditTarget::Transfer(id),
            transfer_fields(options),
            window,
            cx,
        );
    }

    fn reset_transfer_options(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_mut()
            && !editor.busy()
            && matches!(editor.target, EditTarget::Transfer(_))
        {
            for ((_, field), (_, _, value)) in editor
                .fields
                .iter()
                .zip(transfer_fields(Default::default()))
            {
                field.update(cx, |field, cx| field.set(value, cx));
            }
            editor.category_menu = false;
            editor.error = None;
            cx.notify();
        }
    }

    pub(super) fn network_editor(&self, cx: &mut Context<Self>) -> Editor {
        let network = &self.management.network;
        let mut editor = Editor::new(
            EditTarget::Network(NetworkRoute::from_settings(network)),
            [
                (
                    "Preferred listening port (0 for automatic)",
                    "6881",
                    network.listen_port.to_string(),
                ),
                (
                    "Peer connection limit",
                    "300",
                    network.connections.to_string(),
                ),
                (
                    "SOCKS5 IP and port",
                    "127.0.0.1:1080",
                    network
                        .socks5
                        .map(|proxy| proxy.to_string())
                        .unwrap_or_default(),
                ),
                ("VPN interface", "utun3", network.vpn_interface.clone()),
                (
                    "Custom DNS address",
                    "10.0.0.1",
                    network
                        .vpn_dns
                        .map(|dns| dns.to_string())
                        .unwrap_or_default(),
                ),
            ],
            cx,
        );
        editor.dns_preset = DnsPreset::from_address(network.vpn_dns);
        editor
    }

    pub(super) fn edit_tracker(
        &mut self,
        id: i64,
        tracker: Option<(&str, u8)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (url, tier) = tracker.unwrap_or(("", 0));
        self.open_editor(
            EditTarget::Tracker(id, url.into()),
            [
                (
                    "Announce URL",
                    "https://tracker.example/announce",
                    url.into(),
                ),
                ("Tier (0–255)", "0", tier.to_string()),
            ],
            window,
            cx,
        );
    }

    fn open_editor<const N: usize>(
        &mut self,
        target: EditTarget,
        fields: [(&'static str, &'static str, String); N],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = Editor::new(target, fields, cx);
        if let Some((_, field)) = editor.fields.first() {
            window.focus(&field.read(cx).focus);
        }
        self.editor = Some(editor);
        cx.notify();
    }

    pub(super) fn close_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor = None;
        window.focus(if self.settings {
            &self.focus
        } else {
            &self.rows_focus
        });
        cx.notify();
    }

    pub(super) fn save_editor(&mut self, cx: &mut Context<Self>) {
        if self.settings_forms.iter().flatten().any(|form| form.saving) {
            return;
        }
        if let Some(editor) = self.editor.as_mut().filter(|editor| !editor.busy()) {
            editor.save(&self.commands, cx);
        }
    }
}

impl Editor {
    fn new<const N: usize>(
        target: EditTarget,
        fields: [(&'static str, &'static str, String); N],
        cx: &mut Context<Desktop>,
    ) -> Self {
        Self {
            target,
            fields: fields
                .into_iter()
                .map(|(label, placeholder, value)| {
                    (
                        label,
                        cx.new(|cx| {
                            let mut field = TextField::new(placeholder, false, cx);
                            field.set(value, cx);
                            field
                        }),
                    )
                })
                .collect(),
            saving: false,
            previewing: false,
            preview: None,
            dns_preset: DnsPreset::None,
            dns_menu: false,
            category_menu: false,
            error: None,
        }
    }

    pub(super) fn save(
        &mut self,
        commands: &std::sync::mpsc::Sender<Command>,
        cx: &mut Context<Desktop>,
    ) {
        let editor = self;
        let edit = (|| -> anyhow::Result<ManagementEdit> {
            let value = |i: usize| editor.fields[i].1.read(cx).text.trim();
            let bandwidth = |start| -> anyhow::Result<Bandwidth> {
                Ok(Bandwidth {
                    download: speed(value(start))?,
                    upload: speed(value(start + 1))?,
                })
            };
            Ok(match &editor.target {
                EditTarget::Web => {
                    let ip = value(0)
                        .parse()
                        .map_err(|_| anyhow::anyhow!("Enter a numeric LAN IP address"))?;
                    let port = value(1)
                        .parse()
                        .map_err(|_| anyhow::anyhow!("Enter a LAN port from 0 to 65535"))?;
                    let address = std::net::SocketAddr::new(ip, port);
                    let certificate = PathBuf::from(value(2));
                    let private_key = PathBuf::from(value(3));
                    anyhow::ensure!(
                        certificate.is_absolute() && private_key.is_absolute(),
                        "Enter absolute paths to the TLS files"
                    );
                    ManagementEdit::Web(crate::web::WebSettings {
                        enabled: true,
                        address,
                        certificate,
                        private_key,
                    })
                }
                EditTarget::Feed(previous) => {
                    ManagementEdit::Feed(previous.clone(), editor.subscription(cx)?)
                }
                EditTarget::Schedule => {
                    let time = |index| {
                        chrono::NaiveTime::parse_from_str(value(index), "%H:%M")
                            .map_err(|_| anyhow::anyhow!("Enter local times in HH:MM format"))
                    };
                    ManagementEdit::Schedule(fero::BandwidthSchedule {
                        start: time(0)?,
                        end: time(1)?,
                        bandwidth: bandwidth(2)?,
                    })
                }
                EditTarget::Library => ManagementEdit::Library(LibraryLimits {
                    downloads: whole_number(value(0), "Active downloads")?,
                    seeds: whole_number(value(1), "Active seeds")?,
                    bandwidth: bandwidth(2)?,
                    seed_ratio: ratio(value(4))?,
                }),
                EditTarget::Network(route) => {
                    let listen_port = value(0)
                        .parse()
                        .map_err(|_| anyhow::anyhow!("Listening port must be from 0 to 65535"))?;
                    let connections = value(1)
                        .parse::<i32>()
                        .ok()
                        .filter(|&limit| limit > 0)
                        .ok_or_else(|| anyhow::anyhow!("Enter a positive peer connection limit"))?;
                    if *route == NetworkRoute::Vpn {
                        anyhow::ensure!(
                            !value(3).is_empty(),
                            "Enter a VPN interface name or Windows adapter GUID"
                        );
                    }
                    let vpn_dns = if *route == NetworkRoute::Vpn {
                        editor.dns_preset.address(value(4))?
                    } else {
                        None
                    };
                    ManagementEdit::Network(NetworkSettings {
                        listen_port,
                        connections,
                        socks5: (*route == NetworkRoute::Socks5)
                            .then(|| value(2).parse())
                            .transpose()
                            .map_err(|_| anyhow::anyhow!("Enter a SOCKS5 IP address and port"))?,
                        vpn_interface: if *route == NetworkRoute::Vpn {
                            value(3).to_owned()
                        } else {
                            String::new()
                        },
                        vpn_dns,
                    })
                }
                EditTarget::Transfer(id) => ManagementEdit::Transfer(
                    *id,
                    TransferOptions {
                        category: value(0).into(),
                        tags: value(1).into(),
                        bandwidth: bandwidth(2)?,
                        seed_ratio: (!value(4).is_empty())
                            .then(|| ratio(value(4)))
                            .transpose()?,
                    },
                ),
                EditTarget::Tracker(id, old) => {
                    anyhow::ensure!(!value(0).is_empty(), "Enter a tracker URL");
                    let tier = whole_number(value(1), "Tracker tier")?
                        .try_into()
                        .map_err(|_| anyhow::anyhow!("Tracker tier must be from 0 to 255"))?;
                    ManagementEdit::Tracker(*id, old.clone(), value(0).into(), tier)
                }
            })
        })();
        editor.error = match edit {
            Ok(edit) => {
                editor.saving = commands.send(Command::Manage(edit)).is_ok();
                (!editor.saving).then(|| "Transfer engine is unavailable".into())
            }
            Err(error) => Some(error.to_string()),
        };
        cx.notify();
    }

    pub(super) fn did_save(&mut self, cx: &Context<Desktop>) {
        self.saving = false;
        if matches!(self.target, EditTarget::Feed(_))
            && let Ok(feed) = self.subscription(cx)
            && let EditTarget::Feed(previous) = &mut self.target
        {
            *previous = feed.url;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transfer_reset_fields_match_library_inheritance() {
        let [category, tags, download, upload, goal] =
            transfer_fields(TransferOptions::default()).map(|(_, _, value)| value);
        assert!(category.is_empty() && tags.is_empty() && goal.is_empty());
        assert_eq!(speed(&download).unwrap(), 0);
        assert_eq!(speed(&upload).unwrap(), 0);
        assert_eq!(
            transfer_fields(TransferOptions {
                seed_ratio: Some(0),
                ..Default::default()
            })[4]
                .2,
            "0"
        );
    }

    #[test]
    fn vpn_dns_presets_round_trip_existing_addresses() {
        for (preset, address) in [
            (DnsPreset::Vpn, Some("10.64.0.1:53")),
            (DnsPreset::Quad9, Some("9.9.9.9:53")),
            (DnsPreset::Cloudflare, Some("1.1.1.1:53")),
            (DnsPreset::None, None),
        ] {
            let expected = address.map(|address| address.parse().unwrap());
            assert_eq!(preset.address("ignored").unwrap(), expected);
            assert_eq!(DnsPreset::from_address(expected), preset);
        }
        for (text, stored) in [
            ("192.0.2.10", "192.0.2.10:53"),
            ("[2001:db8::10]:5353", "[2001:db8::10]:5353"),
            ("1.1.1.1:5353", "1.1.1.1:5353"),
        ] {
            let expected = Some(stored.parse().unwrap());
            assert_eq!(DnsPreset::Custom.address(text).unwrap(), expected);
            assert_eq!(DnsPreset::from_address(expected), DnsPreset::Custom);
        }
        assert!(DnsPreset::Custom.address("dns.example").is_err());
        assert!(DnsPreset::Custom.address("").is_err());
    }
}

impl Desktop {
    pub(super) fn editor_dialog(
        &self,
        editor: &Editor,
        palette: Palette,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let title = match &editor.target {
            EditTarget::Library => "Library limits",
            EditTarget::Feed(_) => "RSS subscription",
            EditTarget::Schedule => "Bandwidth schedule",
            EditTarget::Web => "LAN access",
            EditTarget::Network(_) => "Network settings",
            EditTarget::Transfer(_) => "Transfer options",
            EditTarget::Tracker(_, old) if old.is_empty() => "Add tracker",
            EditTarget::Tracker(..) => "Edit tracker",
        };
        let controls = Palette {
            interactive: !editor.busy(),
            ..palette
        };
        let transfer = match editor.target {
            EditTarget::Transfer(id) => self.transfers.iter().find(|row| row.id == id),
            _ => None,
        };
        let field = |(i, (label, input)): (usize, &(&'static str, Entity<TextField>))| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap_1()
                .text_sm()
                .child(*label)
                .child(
                    self.input(
                        ("management-input", i),
                        input,
                        palette,
                        editor.busy(),
                        window,
                        cx,
                    )
                    .rounded(px(12.)),
                )
        };
        let pair = |start: usize| {
            div().flex().gap_3().children(
                editor
                    .fields
                    .iter()
                    .enumerate()
                    .skip(start)
                    .take(2)
                    .map(field),
            )
        };
        let section = |label, symbol| {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .rounded(px(16.))
                .p_3()
                .bg(palette.rail)
                .child(icon_label(symbol, label, palette.ink).font_weight(FontWeight::SEMIBOLD))
        };
        let category_and_tags = || {
            let categories: BTreeSet<_> = self
                .management
                .options
                .values()
                .map(|options| options.category.as_str())
                .filter(|category| !category.is_empty())
                .collect();
            let tags = editor.fields[1]
                .1
                .read(cx)
                .text
                .split(',')
                .map(str::trim)
                .filter(|tag| !tag.is_empty())
                .collect::<Vec<_>>();
            let tag_palette = Palette {
                ink: palette.paper,
                field: palette.ink,
                hover: palette.quiet,
                ..controls
            };
            div()
                .flex()
                .flex_row()
                .when(window.viewport_size().width < px(520.), |el| el.flex_col())
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_end()
                                .gap_1()
                                .child(field((0, &editor.fields[0])))
                                .when(!categories.is_empty(), |el| {
                                    el.child(
                                        nav_icon(
                                            "options-categories",
                                            "alt-arrow-down",
                                            "Choose an existing category",
                                            controls,
                                        )
                                        .on_click(
                                            cx.listener(|view, _, _, cx| {
                                                if let Some(editor) = &mut view.editor {
                                                    editor.category_menu = !editor.category_menu;
                                                    cx.notify();
                                                }
                                            }),
                                        ),
                                    )
                                }),
                        )
                        .when(editor.category_menu, |el| {
                            el.child(div().flex().flex_wrap().gap_1().children(
                                categories.into_iter().enumerate().map(|(index, category)| {
                                    let category = category.to_owned();
                                    button(
                                        ("options-category", index),
                                        category.clone(),
                                        controls,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |view, _, _, cx| {
                                            if let Some(editor) = &mut view.editor {
                                                editor.fields[0].1.update(cx, |field, cx| {
                                                    field.set(category.clone(), cx)
                                                });
                                                editor.category_menu = false;
                                                cx.notify();
                                            }
                                        },
                                    ))
                                }),
                            ))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_2()
                        .child(field((1, &editor.fields[1])))
                        .child(div().flex().flex_wrap().gap_1().children(
                            tags.iter().enumerate().map(|(index, tag)| {
                                button(
                                    ("options-tag", index),
                                    format!("#{tag} ×"),
                                    tag_palette,
                                    false,
                                )
                                .text_color(tag_palette.ink)
                                .on_click(cx.listener(
                                    move |view, _, _, cx| {
                                        if let Some(editor) = &mut view.editor {
                                            editor.fields[1].1.update(cx, |field, cx| {
                                                let remaining = field
                                                    .text
                                                    .split(',')
                                                    .map(str::trim)
                                                    .filter(|tag| !tag.is_empty())
                                                    .enumerate()
                                                    .filter_map(|(i, tag)| {
                                                        (i != index).then_some(tag)
                                                    })
                                                    .collect::<Vec<_>>()
                                                    .join(", ");
                                                field.set(remaining, cx);
                                            });
                                            cx.notify();
                                        }
                                    },
                                ))
                            }),
                        )),
                )
        };
        div()
            .id("management-overlay")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .p_3()
            .child(super::motion::backdrop(palette.motion))
            .child(
                div()
                    .id("management-dialog")
                    .w(px(if transfer.is_some() { 680. } else { 480. }))
                    .max_w_full()
                    .max_h_full()
                    .overflow_y_scroll()
                    .rounded(px(24.))
                    .bg(palette.paper)
                    .shadow_lg()
                    .p_5()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .when_some(transfer, |el, row| {
                        el.child(quiet("TRANSFER OPTIONS", palette).font_family(MONO_FONT))
                            .child(self.heading(row.name.clone(), 23.).line_clamp(2))
                    })
                    .when(transfer.is_none(), |el| el.child(self.heading(title, 24.)))
                    .when(transfer.is_none(), |el| {
                        el.children(editor.fields.iter().enumerate().map(field))
                    })
                    .when_some(transfer, |el, _| {
                        el.child(category_and_tags())
                            .child(
                                section("Speed caps", "tuning-2")
                                    .child(pair(2))
                                    .child(quiet("0 uses the library cap.", palette)),
                            )
                            .child(
                                section("Seeding goal", "arrow-up").child(self.ratio_control(
                                    &editor.fields[4].1,
                                    controls,
                                    window,
                                    cx,
                                )),
                            )
                    })
                    .when_some(editor.error.clone(), |el, error| {
                        el.child(quiet(error, palette).text_color(palette.danger))
                    })
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .justify_end()
                            .gap_2()
                            .pt_2()
                            .when(matches!(editor.target, EditTarget::Transfer(_)), |el| {
                                el.child(
                                    quiet_button(
                                        "management-reset",
                                        "Reset to library defaults",
                                        controls,
                                    )
                                    .mr_auto()
                                    .when(
                                        !editor.busy(),
                                        |el| {
                                            el.on_click(cx.listener(|view, _, _, cx| {
                                                view.reset_transfer_options(cx)
                                            }))
                                        },
                                    ),
                                )
                            })
                            .child(
                                button("management-cancel", "Cancel", controls, false)
                                    .when(!editor.busy(), |el| {
                                        el.on_click(cx.listener(Self::cancel_editor))
                                    }),
                            )
                            .child(
                                button(
                                    "management-save",
                                    if editor.saving { "Saving…" } else { "Save" },
                                    controls,
                                    true,
                                )
                                .when(!editor.busy(), |el| {
                                    el.on_click(cx.listener(|view, _, _, cx| view.save_editor(cx)))
                                }),
                            ),
                    )
                    .map(|dialog| {
                        super::motion::reveal_dialog(dialog, "editor-in", palette.motion)
                    }),
            )
    }

    fn ratio_control(
        &self,
        input: &Entity<TextField>,
        palette: Palette,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let text = input.read(cx).text.trim();
        let library_goal = self.management.limits.seed_ratio;
        let value = if text.is_empty() {
            library_goal
        } else {
            ratio(text).unwrap_or(0)
        };
        let fraction = value.min(500) as f32 / 500.;
        let bounds = Rc::new(Cell::new(None::<gpui::Bounds<Pixels>>));
        let measured = Rc::clone(&bounds);
        let set_position = {
            let input = input.clone();
            move |x: Pixels, cx: &mut Context<Self>| {
                if let Some(bounds) = bounds.get().filter(|bounds| bounds.size.width > px(0.)) {
                    let tick = (((x - bounds.origin.x) / bounds.size.width).clamp(0., 1.) * 20.)
                        .round() as u32;
                    input.update(cx, |field, cx| field.set(ratio_text(tick * 25), cx));
                    cx.notify();
                }
            }
        };
        let drag = set_position.clone();
        let ratio_track = div()
            .on_children_prepainted(move |children, _, _| measured.set(children.first().copied()))
            .flex()
            .items_center()
            .flex_1()
            .min_w(px(56.))
            .h(px(32.))
            .px_2()
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(6.))
                    .rounded_full()
                    .bg(palette.track)
                    .child(
                        div()
                            .w(gpui::relative(fraction))
                            .h_full()
                            .rounded_full()
                            .bg(palette.accent_ink),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(gpui::relative(fraction))
                            .ml(px(-6.))
                            .top(px(-3.))
                            .size(px(12.))
                            .rounded_full()
                            .bg(palette.accent_ink),
                    ),
            )
            .when(palette.interactive, |el| {
                el.cursor_pointer()
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |_, event: &gpui::MouseDownEvent, _, cx| {
                            set_position(event.position.x, cx);
                        }),
                    )
                    .on_mouse_move(cx.listener(move |_, event: &gpui::MouseMoveEvent, _, cx| {
                        if event.pressed_button == Some(gpui::MouseButton::Left) {
                            drag(event.position.x, cx);
                        }
                    }))
            });
        let default = if library_goal == 0 {
            "unlimited".into()
        } else {
            ratio_text(library_goal)
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(quiet("Stop at ratio", palette))
                    .child(ratio_track)
                    .child(div().w(px(120.)).flex_none().child(self.input(
                        "management-ratio",
                        input,
                        palette,
                        !palette.interactive,
                        window,
                        cx,
                    ))),
            )
            .child(quiet(
                format!("Blank follows the library goal ({default}). Enter 0 for unlimited."),
                palette,
            ))
    }

    fn cancel_editor(&mut self, _: &gpui::ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.close_editor(window, cx);
    }

    pub(super) fn transfer_options(&self, id: i64, palette: Palette, cx: &Context<Self>) -> Div {
        let position = self
            .management
            .queue
            .iter()
            .position(|&queued| queued == id);
        let mut summary = div().flex().flex_col().gap_1().mt_4();
        if let Some(options) = self.management.options.get(&id) {
            if !options.category.is_empty() {
                summary = summary.child(detail("Category", options.category.clone(), palette));
            }
            if !options.tags.is_empty() {
                summary = summary.child(detail("Tags", options.tags.clone(), palette));
            }
        }
        summary.child(
            div()
                .flex()
                .gap_1()
                .flex_wrap()
                .items_center()
                .child(
                    button(
                        ("edit-transfer", id as usize),
                        "Transfer Options…",
                        palette,
                        false,
                    )
                    .on_click(
                        cx.listener(move |view, _, window, cx| view.edit_transfer(id, window, cx)),
                    ),
                )
                .when_some(position, |el, position| {
                    el.child(quiet(format!("Queue #{}", position + 1), palette).text_xs())
                        .children(
                            [
                                (true, "Earlier", position > 0),
                                (false, "Later", position + 1 < self.management.queue.len()),
                            ]
                            .into_iter()
                            .filter(|&(_, _, enabled)| enabled)
                            .map(|(up, label, _)| {
                                button(("move-transfer", usize::from(up)), label, palette, false)
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.send(Command::MoveInQueue(id, up), cx)
                                    }))
                            }),
                        )
                }),
        )
    }

    pub(super) fn tracker_actions(
        &self,
        id: i64,
        index: usize,
        tracker: &Tracker,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Div {
        let edit_url = tracker.url.clone();
        let remove_url = tracker.url.clone();
        let tier = tracker.tier;
        div()
            .flex()
            .gap_1()
            .flex_wrap()
            .child(
                quiet_button(("edit-tracker", index), "Edit…", palette).on_click(cx.listener(
                    move |view, _, window, cx| {
                        view.edit_tracker(id, Some((&edit_url, tier)), window, cx)
                    },
                )),
            )
            .child(
                quiet_button(("remove-tracker", index), "Remove", palette).on_click(cx.listener(
                    move |view, _, _, cx| {
                        view.send(
                            Command::Manage(ManagementEdit::Tracker(
                                id,
                                remove_url.clone(),
                                String::new(),
                                0,
                            )),
                            cx,
                        );
                    },
                )),
            )
    }

    pub(super) fn selection_mode_button(
        &self,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        button(
            "selection-mode",
            if self.selecting {
                icon_label("close", "Done", palette.quiet)
            } else {
                icon_label("check", "Select", palette.quiet)
            },
            palette,
            false,
        )
        .h(px(40.))
        .flex_none()
        .on_click(cx.listener(|view, _, _, cx| {
            view.selecting = !view.selecting;
            view.bulk_selection.clear();
            cx.notify();
        }))
    }

    pub(super) fn selection_toolbar(
        &self,
        rows: &[&Transfer],
        palette: Palette,
        cx: &Context<Self>,
    ) -> Div {
        let ids: Vec<_> = rows.iter().map(|row| row.id).collect();
        let selected: Vec<_> = ids
            .iter()
            .copied()
            .filter(|id| self.bulk_selection.contains(id))
            .collect();
        let all = !ids.is_empty() && selected.len() == ids.len();
        let matching = ids.len();
        let toolbar = Palette {
            ink: palette.paper,
            quiet: palette.paper,
            field: palette.paper.blend(Rgba {
                a: 0.14,
                ..palette.ink
            }),
            hover: palette.paper.blend(Rgba {
                a: 0.22,
                ..palette.ink
            }),
            focus_ring: palette.paper,
            ..palette
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .mb_2()
            .p_2()
            .rounded(px(26.))
            .bg(palette.ink)
            .text_color(toolbar.ink)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .flex_1()
                    .min_w(px(155.))
                    .text_sm()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .child(format!("{} selected", selected.len())),
                    )
                    .child(quiet(format!("of {matching} matching"), toolbar).text_xs()),
            )
            .child(
                button(
                    "select-visible",
                    if all {
                        "Clear visible"
                    } else {
                        "Select visible"
                    },
                    toolbar,
                    false,
                )
                .bg(palette.ink)
                .map(|el| {
                    if ids.is_empty() {
                        el.opacity(0.45).tab_index(-1)
                    } else {
                        el
                    }
                })
                .on_click(cx.listener(move |view, _, _, cx| {
                    for &id in &ids {
                        if all {
                            view.bulk_selection.remove(&id);
                        } else {
                            view.bulk_selection.insert(id);
                        }
                    }
                    cx.notify();
                })),
            )
            .when(!selected.is_empty(), |el| {
                el.children([(true, "pause", "Pause"), (false, "play", "Resume")].map(
                    |(paused, glyph, label)| {
                        let ids = selected.clone();
                        button(
                            ("bulk-pause", usize::from(paused)),
                            icon_label(glyph, label, toolbar.quiet),
                            toolbar,
                            false,
                        )
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.send(Command::PauseMany(ids.clone(), paused), cx)
                        }))
                    },
                ))
                .child(
                    button(
                        "bulk-remove",
                        icon_label("list-minus", "Remove…", toolbar.ink),
                        toolbar,
                        false,
                    )
                    .tooltip(make_tooltip("Keep downloaded files", palette))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.send(Command::RemoveMany(selected.clone()), cx)
                    })),
                )
            })
            .child(
                nav_icon("selection-mode", "close", "Done selecting", palette)
                    .bg(palette.paper)
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.selecting = false;
                        view.bulk_selection.clear();
                        cx.notify();
                    })),
            )
    }
}

fn whole_number(text: &str, label: &str) -> anyhow::Result<u32> {
    if text.is_empty() {
        return Ok(0);
    }
    text.parse()
        .map_err(|_| anyhow::anyhow!("{label} must be a nonnegative whole number"))
}

fn speed(text: &str) -> anyhow::Result<i32> {
    let value = if text.is_empty() {
        0.
    } else {
        text.parse::<f64>().unwrap_or(f64::NAN) * 1024.
    };
    anyhow::ensure!(
        (0. ..=f64::from(i32::MAX)).contains(&value),
        "Enter a nonnegative speed cap in KiB/s"
    );
    Ok(value.round() as i32)
}

fn transfer_fields(options: TransferOptions) -> [(&'static str, &'static str, String); 5] {
    [
        ("Category", "Category name", options.category),
        ("Tags (comma-separated)", "Tag names", options.tags),
        (
            "Download (KiB/s)",
            "0",
            speed_text(options.bandwidth.download),
        ),
        ("Upload (KiB/s)", "0", speed_text(options.bandwidth.upload)),
        (
            "Stop at ratio",
            "Library default",
            options.seed_ratio.map(ratio_text).unwrap_or_default(),
        ),
    ]
}

pub(super) fn speed_text(value: i32) -> String {
    (f64::from(value) / 1024.).to_string()
}

fn ratio(text: &str) -> anyhow::Result<u32> {
    let value = if text.is_empty() {
        0.
    } else {
        text.parse::<f64>().unwrap_or(f64::NAN) * 100.
    };
    anyhow::ensure!(
        (0. ..=f64::from(u32::MAX)).contains(&value),
        "Enter a nonnegative seeding ratio"
    );
    Ok(value.round() as u32)
}

pub(super) fn ratio_text(value: u32) -> String {
    (f64::from(value) / 100.).to_string()
}

impl Editor {
    pub(super) fn busy(&self) -> bool {
        self.saving || self.previewing
    }

    fn subscription(&self, cx: &Context<Desktop>) -> anyhow::Result<fero::Subscription> {
        let value = |index: usize| self.fields[index].1.read(cx).text.trim().to_owned();
        fero::Subscription {
            url: value(0),
            include: value(1),
            exclude: value(2),
        }
        .validate()
    }
}
