use crate::{
    BackTab, Command, Dismiss, Event, Find, LiveDetails, LiveInspector, OpenAdd, OpenSettings,
    PasteMagnet, Submit, Tab, ToggleSidebar,
    icons::{BRAND, icon},
    is_torrent,
    preferences::{Accent, Preferences, Theme},
    text_field::TextField,
};
mod management;
mod motion;
mod settings;

use fero::{Management, PieceMap, Source, TorrentFile, Transfer, TransferOptions};
use gpui::{
    Bounds, Context, Div, ElementId, Entity, ExternalPaths, FocusHandle, Font, FontFeatures,
    FontWeight, ListAlignment, ListOffset, ListState, MouseButton, PathBuilder, Pixels, Point,
    PromptButton, PromptLevel, Rgba, ScrollHandle, Stateful, Window, WindowAppearance, canvas,
    deferred, div, fill, font, img, point, prelude::*, px, relative, rgb, size,
};
use management::Editor;
use motion::{ProgressTrack, reveal};
use settings::SettingsSection;
use std::{
    borrow::Cow,
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        mpsc::{Receiver, Sender},
    },
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
struct Palette {
    paper: Rgba,
    rail: Rgba,
    chrome: Rgba,
    field: Rgba,
    ink: Rgba,
    quiet: Rgba,
    line: Rgba,
    outline: Rgba,
    focus_ring: Rgba,
    hover: Rgba,
    select: Rgba,
    accent: Rgba,
    on_accent: Rgba,
    accent_ink: Rgba,
    download: Rgba,
    danger: Rgba,
    seed: Rgba,
    amber: Rgba,
    blue: Rgba,
    tile_colors: [(Rgba, Rgba); 4],
    track: Rgba,
    interactive: bool,
    motion: bool,
    keyboard_focus: bool,
}

impl Palette {
    /// Fill for an unticked box or radio. With no border, this alone has to show the control.
    fn unticked(self) -> Rgba {
        Rgba {
            a: 0.65,
            ..self.quiet
        }
    }

    fn new(appearance: WindowAppearance, theme: Theme, accent: Accent) -> Self {
        let dark = match theme {
            Theme::System => matches!(
                appearance,
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
            Theme::Light => false,
            Theme::Dark => true,
        };
        let color = |light, night| rgb(if dark { night } else { light });
        // `accent` fills controls. `accent_ink` is the shade that stays readable as text on the surfaces.
        let (accent, accent_ink, select) = match accent {
            Accent::Signal => (
                rgb(0xc6f24e),
                color(0x4a6600, 0xc6f24e),
                color(0xddebb5, 0x283318),
            ),
            Accent::Tide => (
                rgb(0x5ed0e6),
                color(0x0b6475, 0x5ed0e6),
                color(0xcaeaf1, 0x16323a),
            ),
            Accent::Flare => (
                rgb(0xff9156),
                color(0x9a3e0b, 0xff9156),
                color(0xfbdccb, 0x38261b),
            ),
            Accent::Iris => (
                rgb(0xb9a6ff),
                color(0x5238b8, 0xb9a6ff),
                color(0xe3dcfb, 0x2a2542),
            ),
        };
        Self {
            paper: color(0xeef0ec, 0x0e1012),
            rail: color(0xffffff, 0x15181b),
            chrome: color(0xf7f8f5, 0x121518),
            field: color(0xe0e4dc, 0x262c31),
            ink: color(0x14171a, 0xecede8),
            quiet: color(0x4d5459, 0xa0a7ad),
            line: color(0xdde1da, 0x23292d),
            outline: color(0xbcc3b9, 0x3a424a),
            focus_ring: accent_ink,
            hover: color(0xd2d8ce, 0x2f363c),
            select,
            accent,
            on_accent: rgb(0x0e1012),
            accent_ink,
            // State colour, not accent: Flare and Iris would match the error and file-list colours.
            download: color(0x4a6600, 0xc6f24e),
            danger: color(0x9a370b, 0xff9156),
            seed: color(0x1a5c9e, 0x73b8ff),
            amber: color(0x705400, 0xe8c766),
            blue: color(0x5238b8, 0xb9a6ff),
            tile_colors: [
                (color(0xfbe5d8, 0x2e2119), color(0x9a370b, 0xff9156)),
                (color(0xdcebfa, 0x17263a), color(0x1a5c9e, 0x73b8ff)),
                (color(0xf4ebcb, 0x2c2716), color(0x705400, 0xe8c766)),
                (color(0xe8e2fb, 0x242038), color(0x5238b8, 0xb9a6ff)),
            ],
            track: color(0xd5dad2, 0x262b30),
            interactive: true,
            motion: true,
            keyboard_focus: false,
        }
    }
}

const FILTERS: [&str; 10] = [
    "All transfers",
    "Downloading",
    "Seeding",
    "Paused",
    "Waiting for peers",
    "Fetching metadata",
    "Error",
    "Queued",
    "Ratio reached",
    "Completed",
];
const BODY_FONT: &str = "Fero Onest";
const HEADING_FONT: &str = "Fero Bricolage";
/// Rates, sizes, counts and paths.
const MONO_FONT: &str = "Fero Mono";
const FILTER_ICONS: [&str; FILTERS.len()] = [
    "list",
    "arrow-down",
    "arrow-up",
    "pause",
    "clock-circle",
    "magnet",
    "danger-circle",
    "clock-circle",
    "stop",
    "check",
];
const FILTER_LABELS: [&str; FILTERS.len()] = [
    "All",
    "Downloading",
    "Seeding",
    "Paused",
    "Waiting",
    "Metadata",
    "Errors",
    "Queued",
    "Goal reached",
    "Completed",
];
const COMPLETED_FILTER: usize = FILTERS.len() - 1;
const FILTER_ORDER: [usize; FILTERS.len()] = [0, 1, 2, 4, 3, 6, COMPLETED_FILTER, 5, 7, 8];
const FILE_PAGE_SIZE: usize = 80;
const VIRTUAL_ROW_THRESHOLD: usize = 40;
const RATE_INTERVAL: Duration = Duration::from_secs(4);
const RATE_WINDOW: Duration = Duration::from_secs(60);
const RATE_SAMPLES: usize = (RATE_WINDOW.as_secs() / RATE_INTERVAL.as_secs()) as usize + 1;
const CARD_RADIUS: f32 = 24.;

const ROW_STATE_WIDTH: f32 = 126.;
const ROW_PROGRESS_WIDTH: f32 = 136.;
const ROW_RATE_WIDTH: f32 = 96.;

#[derive(Clone, Copy, PartialEq, Eq)]
enum LabelKind {
    Category,
    Tag,
}

impl LabelKind {
    fn names(self, options: &TransferOptions) -> impl Iterator<Item = &str> {
        let value = match self {
            Self::Category => &options.category,
            Self::Tag => &options.tags,
        };
        value
            .split(move |character| self == Self::Tag && character == ',')
            .map(str::trim)
    }

    fn matches(self, options: Option<&TransferOptions>, key: &str) -> bool {
        options.is_some_and(|options| self.names(options).any(|name| name.to_lowercase() == key))
    }

    fn counts<'a>(
        self,
        options: impl Iterator<Item = &'a TransferOptions>,
    ) -> impl Iterator<Item = (String, &'a str, usize)> {
        let mut counts = BTreeMap::new();
        for (index, options) in options.enumerate() {
            for name in self.names(options).filter(|name| !name.is_empty()) {
                let (_, count, last_transfer) =
                    counts.entry(name.to_lowercase()).or_insert((name, 0, None));
                if *last_transfer != Some(index) {
                    *count += 1;
                    *last_transfer = Some(index);
                }
            }
        }
        counts
            .into_iter()
            .map(|(key, (label, count, _))| (key, label, count))
    }
}

#[derive(Clone, PartialEq, Eq)]
enum LibraryFilter {
    Status(usize),
    Label(LabelKind, String),
}

impl LibraryFilter {
    const ALL: Self = Self::Status(0);

    fn matches_status(index: usize, row: &Transfer) -> bool {
        match index {
            0 => true,
            COMPLETED_FILTER => row.finished,
            _ => row.state == FILTERS[index],
        }
    }

    fn matches(&self, row: &Transfer, options: Option<&TransferOptions>) -> bool {
        match self {
            Self::Status(index) => Self::matches_status(*index, row),
            Self::Label(kind, key) => kind.matches(options, key),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SortBy {
    Recent,
    Name,
    Progress,
    Rate,
    Queue,
}

impl SortBy {
    const OPTIONS: [(Self, &'static str); 5] = [
        (Self::Recent, "Recently added"),
        (Self::Name, "Name"),
        (Self::Progress, "Progress"),
        (Self::Rate, "Transfer rate"),
        (Self::Queue, "Queue position"),
    ];
}

#[derive(Clone, Copy, PartialEq)]
enum AddMode {
    Magnet,
    File,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InspectorTab {
    Overview,
    Files,
    Peers,
    Trackers,
}

#[derive(Clone, Copy)]
enum ResizablePane {
    Sidebar,
    InspectorWidth,
    InspectorHeight,
}

#[derive(Clone, Copy, PartialEq)]
enum Picker {
    Torrent,
    Destination,
    DefaultFolder,
    WatchFolders,
    QbitProfile,
    MigrationDestination,
}

#[derive(Default)]
struct SpaceCheck {
    revision: u64,
    destination: Option<PathBuf>,
    result: Option<Result<u64, String>>,
}

impl SpaceCheck {
    fn request(&mut self, path: Option<PathBuf>, revision: &mut u64) -> Option<Command> {
        if self.destination == path {
            return None;
        }
        *revision += 1;
        self.revision = *revision;
        self.destination = path.clone();
        self.result = None;
        path.map(|path| Command::CheckDestinationSpace(self.revision, path))
    }

    fn matches(&self, revision: u64, path: Option<PathBuf>) -> bool {
        self.revision == revision && self.destination == path
    }
}

struct Draft {
    revision: u64,
    mode: AddMode,
    file: Option<PathBuf>,
    start_paused: bool,
    start_immediately: bool,
    requested_magnet: Option<String>,
    previewing: bool,
    preview_started: Instant,
    space: SpaceCheck,
    submitting: bool,
    files: Vec<TorrentFile>,
    collapsed_folders: HashSet<PathBuf>,
    skipped: BTreeSet<u32>,
    reviewed: Option<u32>,
    file_limit: usize,
    error: Option<String>,
}

pub struct Desktop {
    commands: Sender<Command>,
    transfers: Vec<Transfer>,
    management: Arc<Management>,
    management_loaded: bool,
    editor: Option<Editor>,
    selecting: bool,
    bulk_selection: HashSet<i64>,
    download_history: HashMap<i64, VecDeque<(Instant, i32)>>,
    traffic_history: [VecDeque<i64>; 2],
    traffic_open: bool,
    last_rate_sample: Option<Instant>,
    selected: Option<i64>,
    filter: LibraryFilter,
    sort: SortBy,
    sort_open: bool,
    file_priority_open: Option<(i64, u32)>,
    search: Entity<TextField>,
    query: String,
    magnet: Entity<TextField>,
    destination: Entity<TextField>,
    file_search: Entity<TextField>,
    file_scroll: ScrollHandle,
    add_scroll: ScrollHandle,
    add_destination_focus: FocusHandle,
    add_source_focus: FocusHandle,
    add_review_focus: FocusHandle,
    focus: FocusHandle,
    keyboard_focus: bool,
    rows_focus: FocusHandle,
    previous_focus: Option<FocusHandle>,
    list_scroll: ScrollHandle,
    virtual_list: ListState,
    inspected_rows: Vec<i64>,
    narrow_scroll: ScrollHandle,
    draft: Option<Draft>,
    open_queue: VecDeque<Source>,
    preferences: Preferences,
    settings: bool,
    settings_section: Option<SettingsSection>,
    settings_recent: SettingsSection,
    settings_forms: [Option<Editor>; 5],
    settings_scroll: ScrollHandle,
    about_notices_open: bool,
    default_folder_field: Entity<TextField>,
    default_folder_space: SpaceCheck,
    folder_error: Option<String>,
    folder_saving: bool,
    starts_at_login: Option<bool>,
    web_settings: Option<crate::web::WebSettings>,
    web_running: bool,
    network_interfaces: Option<Result<Vec<fero::NetworkInterface>, String>>,
    network_choices_open: Option<settings::NetworkChoice>,
    web_password: Option<String>,
    migration: Option<fero::MigrationPreview>,
    migration_destinations: HashMap<usize, Entity<TextField>>,
    migration_selected: HashSet<usize>,
    migration_invalid: HashSet<usize>,
    migration_status: HashMap<usize, fero::ImportDestination>,
    migration_revision: u64,
    migration_problems_only: bool,
    migration_list: ListState,
    migration_importing: bool,
    migration_picker: Option<(usize, Entity<TextField>)>,
    inspector_tab: InspectorTab,
    inspector_open: bool,
    inspector_scroll: ScrollHandle,
    sidebar_width: Option<Pixels>,
    inspector_width: Option<Pixels>,
    inspector_height: Option<Pixels>,
    resize_drag: Option<(ResizablePane, Pixels, Point<Pixels>)>,
    inspected_id: Option<i64>,
    shown_inspector_id: Option<i64>,
    inspected_files: Option<Result<Vec<TorrentFile>, String>>,
    live_inspector: Option<LiveInspector>,
    live_details: Option<LiveDetails>,
    inspector_item_limit: usize,
    revision: u64,
    error: Option<String>,
    body_font: Font,
    heading_font: Font,
}

impl Desktop {
    pub fn new(
        commands: Sender<Command>,
        events: Rc<Receiver<Event>>,
        opened: Rc<Receiver<Source>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let text = cx.text_system();
        // GPUI matches named faces, so these are fixed weights cut from the variable fonts.
        macro_rules! faces {
            ($($file:literal),+) => {
                vec![$(Cow::Borrowed(
                    include_bytes!(concat!("../design/fonts/", $file, ".ttf")).as_slice(),
                )),+]
            };
        }
        let loaded = text
            .add_fonts(faces!(
                "Fero-Onest-Regular",
                "Fero-Onest-SemiBold",
                "Fero-Onest-Bold",
                "Fero-Bricolage-Bold",
                "Fero-Mono-Regular",
                "Fero-Mono-Bold"
            ))
            .is_ok();
        let mut body_font = font(if loaded { BODY_FONT } else { ".SystemUIFont" });
        body_font.features = FontFeatures(Arc::new(vec![("tnum".into(), 1)]));
        let heading_font = if loaded {
            font(HEADING_FONT)
        } else {
            body_font.clone()
        };

        let search = cx.new(|cx| TextField::new("Search transfers", false, cx));
        let magnet = cx.new(|cx| TextField::new("Paste a magnet link", true, cx));
        let destination = cx.new(|cx| TextField::new("Enter a download folder", false, cx));
        let default_folder_field =
            cx.new(|cx| TextField::new("Enter a download folder", false, cx));
        let file_search = cx.new(|cx| TextField::new("Find a file", false, cx));
        cx.observe(&search, |view, field, cx| {
            let query = field.read(cx).text.trim().to_lowercase();
            if view.query != query {
                view.query = query;
                view.reset_list_scroll();
                view.sync_inspector();
                cx.notify();
            }
        })
        .detach();
        cx.observe(&destination, |view, _, cx| {
            view.check_destination_space(cx);
            cx.notify();
        })
        .detach();
        cx.observe(&default_folder_field, |view, field, cx| {
            if view.settings
                && let Some(command) = view
                    .default_folder_space
                    .request(absolute_folder(&field.read(cx).text), &mut view.revision)
            {
                view.send(command, cx);
            }
            cx.notify();
        })
        .detach();
        cx.observe(&file_search, |view, _, cx| {
            if let Some(draft) = &mut view.draft {
                draft.file_limit = FILE_PAGE_SIZE;
            }
            view.file_scroll.set_offset(gpui::Point::default());
            cx.notify();
        })
        .detach();
        cx.observe(&magnet, |view, field, cx| {
            if view
                .draft
                .as_ref()
                .and_then(|draft| draft.requested_magnet.as_deref())
                .is_some_and(|start| start != field.read(cx).text.trim())
                && view.draft.as_ref().is_some_and(|draft| !draft.submitting)
            {
                view.reset_preview();
            }
            cx.notify();
        })
        .detach();
        cx.observe_window_appearance(window, |_, _, cx| cx.notify())
            .detach();
        cx.spawn_in(window, async move |view, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(125))
                    .await;
                if view
                    .update_in(cx, |view, window, cx| {
                        let mut changed = false;
                        for event in events.try_iter() {
                            view.on_event(event, window, cx);
                            changed = true;
                        }
                        view.open_queue.extend(opened.try_iter());
                        if view.draft.is_none()
                            && view.editor.is_none()
                            && let Some(source) = view.open_queue.pop_front()
                        {
                            view.begin_add(Some(source), window, cx);
                            window.activate_window();
                            changed = true;
                        }
                        if changed {
                            view.sync_inspector();
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let focus = cx.focus_handle();
        window.focus(&focus);
        Self {
            commands,
            search,
            query: String::new(),
            magnet,
            destination,
            file_search,
            file_scroll: ScrollHandle::new(),
            add_scroll: ScrollHandle::new(),
            add_destination_focus: cx.focus_handle(),
            add_source_focus: cx.focus_handle(),
            add_review_focus: cx.focus_handle(),
            focus,
            keyboard_focus: false,
            rows_focus: cx.focus_handle().tab_stop(true),
            transfers: Vec::new(),
            management: Arc::default(),
            management_loaded: false,
            editor: None,
            selecting: false,
            bulk_selection: HashSet::new(),
            download_history: HashMap::new(),
            traffic_history: Default::default(),
            traffic_open: false,
            last_rate_sample: None,
            selected: None,
            filter: LibraryFilter::ALL,
            sort: SortBy::Recent,
            sort_open: false,
            file_priority_open: None,
            draft: None,
            previous_focus: None,
            list_scroll: ScrollHandle::new(),
            virtual_list: ListState::new(0, ListAlignment::Top, px(250.)),
            inspected_rows: Vec::new(),
            narrow_scroll: ScrollHandle::new(),
            preferences: Preferences::default(),
            settings: false,
            settings_section: None,
            settings_recent: SettingsSection::Downloads,
            settings_forms: Default::default(),
            settings_scroll: ScrollHandle::new(),
            about_notices_open: false,
            default_folder_field,
            default_folder_space: SpaceCheck::default(),
            folder_error: None,
            folder_saving: false,
            starts_at_login: None,
            web_settings: None,
            web_running: false,
            network_interfaces: None,
            network_choices_open: None,
            web_password: None,
            migration: None,
            migration_destinations: HashMap::new(),
            migration_selected: HashSet::new(),
            migration_invalid: HashSet::new(),
            migration_status: HashMap::new(),
            migration_revision: 0,
            migration_problems_only: false,
            migration_list: ListState::new(0, ListAlignment::Top, px(0.)),
            migration_importing: false,
            migration_picker: None,
            inspector_tab: InspectorTab::Overview,
            inspector_open: true,
            inspector_scroll: ScrollHandle::new(),
            sidebar_width: None,
            inspector_width: None,
            inspector_height: None,
            resize_drag: None,
            inspected_id: None,
            shown_inspector_id: None,
            inspected_files: None,
            live_inspector: None,
            live_details: None,
            inspector_item_limit: FILE_PAGE_SIZE,
            revision: 0,
            error: None,
            body_font,
            heading_font,
            open_queue: VecDeque::new(),
        }
    }

    fn reset_preview(&mut self) {
        if let Some(draft) = self.draft.as_mut() {
            self.add_scroll.set_offset(Point::default());
            self.revision += 1;
            draft.revision = self.revision;
            draft.requested_magnet = None;
            draft.previewing = false;
            draft.files.clear();
            draft.collapsed_folders.clear();
            draft.skipped.clear();
            draft.reviewed = None;
            draft.error = None;
            let _ = self.commands.send(Command::CancelPreview);
        }
    }

    fn begin_add(&mut self, source: Option<Source>, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.is_some() {
            if let Some(source) = source {
                self.open_queue.push_back(source);
            }
            return;
        }
        if self.draft.is_some() {
            if let Some(source) = source {
                self.open_queue.push_back(source);
            }
            return;
        }
        self.previous_focus = window.focused(cx);
        self.sort_open = false;
        self.add_scroll.set_offset(Point::default());
        self.revision += 1;
        self.draft = Some(Draft {
            revision: self.revision,
            mode: AddMode::Magnet,
            file: None,
            start_paused: self.preferences.start_paused,
            start_immediately: self.preferences.start_immediately,
            requested_magnet: None,
            previewing: false,
            preview_started: Instant::now(),
            space: SpaceCheck::default(),
            submitting: false,
            files: Vec::new(),
            collapsed_folders: HashSet::new(),
            skipped: BTreeSet::new(),
            reviewed: None,
            file_limit: FILE_PAGE_SIZE,
            error: None,
        });
        let text = match &source {
            Some(Source::Magnet(link)) => link.clone(),
            _ => String::new(),
        };
        self.magnet.update(cx, |field, cx| field.set(text, cx));
        let path = self.preferences.download_folder();
        self.set_destination(path.as_deref(), cx);
        self.check_destination_space(cx);
        self.clear_file_search(cx);
        if let Some(Source::File(path)) = source {
            self.set_file(path);
            window.focus(&self.focus);
        } else {
            window.focus(&self.magnet.read(cx).focus);
        }
        cx.notify();
    }

    fn close_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.draft = None;
        let _ = self.commands.send(Command::CancelPreview);
        window.focus(self.previous_focus.take().as_ref().unwrap_or(&self.focus));
        cx.notify();
    }

    fn reveal_add_focus(&self, window: &Window, cx: &Context<Self>) {
        if self.draft.is_none() {
            return;
        }
        if self.add_destination_focus.contains_focused(window, cx) {
            self.add_scroll
                .set_offset(point(px(0.), -self.add_scroll.max_offset().height));
        } else if self.add_source_focus.contains_focused(window, cx)
            || self.add_review_focus.contains_focused(window, cx)
        {
            self.add_scroll.set_offset(Point::default());
        }
    }

    pub(super) fn report_error(&mut self, message: String, cx: &mut Context<Self>) {
        self.error = Some(message);
        cx.notify();
    }

    fn on_event(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::Preferences(preferences) => {
                self.preferences = preferences;
                if self.settings {
                    self.fill_default_folder(cx);
                }
            }
            Event::DefaultFolder(result) => {
                self.folder_saving = false;
                match result {
                    Ok(folder) => {
                        self.preferences.default_folder = folder;
                        self.folder_error = None;
                        self.fill_default_folder(cx);
                    }
                    Err(error) => self.folder_error = Some(error),
                }
            }
            Event::Files(id, result) if self.inspected_id == Some(id) => {
                self.inspected_files = Some(result);
            }
            Event::Files(..) => {}
            Event::Transfers(transfers, details, management) => {
                if self
                    .selected
                    .is_some_and(|id| !transfers.iter().any(|row| row.id == id))
                {
                    self.selected = None;
                }
                self.sample_rates(&transfers);
                if !self.bulk_selection.is_empty() {
                    let ids: HashSet<_> = transfers.iter().map(|row| row.id).collect();
                    self.bulk_selection.retain(|id| ids.contains(id));
                }
                self.transfers = transfers;
                self.management = management;
                self.management_loaded = true;
                self.live_details = details;
            }
            Event::ManagementSaved(result) => match result {
                Ok(()) if self.editor.as_ref().is_some_and(|editor| editor.saving) => {
                    self.close_editor(window, cx)
                }
                Err(error) => {
                    if let Some(editor) = self.editor.as_mut().filter(|editor| editor.saving) {
                        editor.saving = false;
                        editor.error = Some(error);
                    } else if let Some(form) = self
                        .settings_forms
                        .iter_mut()
                        .flatten()
                        .find(|form| form.saving)
                    {
                        form.saving = false;
                        form.error = Some(error);
                    } else {
                        self.error = Some(error);
                    }
                }
                Ok(()) => {
                    if let Some(form) = self
                        .settings_forms
                        .iter_mut()
                        .flatten()
                        .find(|form| form.saving)
                    {
                        form.did_save(cx);
                    }
                }
            },
            Event::StartAtLogin(enabled) => self.starts_at_login = Some(enabled),
            Event::NetworkInterfaces(result) => self.network_interfaces = Some(result),
            Event::WebState(settings, running) => {
                self.web_settings = settings;
                self.web_running = running;
            }
            Event::WebPassword(password) => self.web_password = password,
            Event::FeedPreview(editor, result) => self.feed_preview(editor, result),
            Event::MigrationPreview(result) => match result {
                Ok(preview) => {
                    self.migration_revision += 1;
                    self.migration_status.clear();
                    self.migration_invalid.clear();
                    self.migration_destinations.clear();
                    self.migration_problems_only = false;
                    self.migration_list.reset(0);
                    self.migration_selected = preview
                        .items
                        .iter()
                        .enumerate()
                        .filter_map(|(index, item)| {
                            (!item.duplicate && !item.bytes.is_empty()).then_some(index)
                        })
                        .collect();
                    self.migration = Some(preview);
                }
                Err(error) => self.error = Some(error),
            },
            Event::MigrationDestinationChecked(revision, index, path, status) => {
                if self.migration_revision == revision
                    && self.migration.is_some()
                    && self
                        .migration_destinations
                        .get(&index)
                        .is_some_and(|field| Path::new(field.read(cx).text.trim()) == path)
                {
                    self.migration_invalid.remove(&index);
                    self.migration_status.insert(index, status);
                }
            }
            Event::MigrationInvalidDestinations(rows) => {
                self.migration_importing = false;
                self.migration_invalid = rows.into_iter().collect();
                if self.migration_problems_only {
                    self.migration_list.reset(0);
                }
            }
            Event::MigrationImported(result) => {
                self.migration_importing = false;
                match result {
                    Ok(count) => {
                        self.migration = None;
                        self.migration_destinations.clear();
                        self.error = Some(format!(
                            "Imported {count} transfers paused; files are being checked."
                        ));
                    }
                    Err(error) => {
                        self.migration = None;
                        self.migration_destinations.clear();
                        self.error = Some(error);
                    }
                }
            }
            Event::Error(error) => self.error = Some(error),
            Event::DestinationSpace(revision, result) => {
                let entered = self.entered_destination(cx);
                if let Some(draft) = &mut self.draft
                    && draft.space.matches(revision, entered)
                {
                    draft.space.result = Some(result);
                } else if self.settings
                    && self.default_folder_space.matches(
                        revision,
                        absolute_folder(&self.default_folder_field.read(cx).text),
                    )
                {
                    self.default_folder_space.result = Some(result);
                }
            }
            Event::Prepared(revision, result) => {
                if let Some(draft) = &mut self.draft
                    && draft.revision == revision
                {
                    draft.previewing = false;
                    match result {
                        Ok(mut files) => {
                            files.sort_by(|left, right| {
                                Path::new(&left.path).cmp(Path::new(&right.path))
                            });
                            draft.reviewed = files.first().map(|file| file.index);
                            if files.is_empty() {
                                draft.error =
                                    Some("This torrent contains no downloadable files".into());
                            }
                            draft.files = files;
                        }
                        Err(error) => draft.error = Some(error),
                    }
                }
            }
            Event::Added(revision, result) => {
                if let Some(draft) = &mut self.draft
                    && draft.revision == revision
                {
                    draft.submitting = false;
                    match result {
                        Ok(id) => {
                            self.settings = false;
                            self.web_password = None;
                            self.inspector_tab = InspectorTab::Overview;
                            self.inspector_open = true;
                            self.inspector_scroll.set_offset(gpui::Point::default());
                            self.selected = Some(id);
                            self.filter = LibraryFilter::ALL;
                            self.search
                                .update(cx, |field, cx| field.set(String::new(), cx));
                            self.close_add(window, cx);
                            // The worker publishes the new row immediately after this event.
                            window.focus(&self.rows_focus);
                        }
                        Err(error) => draft.error = Some(error),
                    }
                }
            }
        }
    }

    fn set_mode(&mut self, mode: AddMode, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(draft) = &self.draft
            && draft.mode != mode
            && !draft.submitting
        {
            self.reset_preview();
            self.clear_file_search(cx);
            self.draft.as_mut().unwrap().mode = mode;
            if mode == AddMode::Magnet {
                window.focus(&self.magnet.read(cx).focus);
            } else if let Some(path) = self.draft.as_ref().and_then(|draft| draft.file.clone()) {
                self.prepare(Source::File(path));
            }
            cx.notify();
        }
    }

    fn set_file(&mut self, path: PathBuf) {
        self.reset_preview();
        let draft = self.draft.as_mut().unwrap();
        draft.mode = AddMode::File;
        draft.file = Some(path.clone());
        self.prepare(Source::File(path));
    }

    fn pick_path(&mut self, target: Picker, window: &mut Window, cx: &mut Context<Self>) {
        let revision = self.draft.as_ref().map(|draft| draft.revision);
        if self.draft.as_ref().is_some_and(|draft| draft.submitting) {
            return;
        }
        let directory = target != Picker::Torrent;
        let picker = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: !directory,
            directories: directory,
            multiple: target == Picker::WatchFolders,
            prompt: Some(
                if target == Picker::WatchFolders {
                    "Choose Folders to Watch"
                } else if target == Picker::QbitProfile {
                    "Choose qBittorrent Profile"
                } else if target == Picker::MigrationDestination {
                    "Choose Existing Save Folder"
                } else if directory {
                    "Choose Folder"
                } else {
                    "Choose Torrent"
                }
                .into(),
            ),
        });
        cx.spawn_in(window, async move |view, cx| {
            let result = picker
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result.map_err(|error| error.to_string()));
            let _ = view.update(cx, |view, cx| {
                if target == Picker::QbitProfile {
                    if let Ok(Some(path)) =
                        result.map(|paths| paths.and_then(|paths| paths.into_iter().next()))
                    {
                        view.send(Command::PreviewMigration(path), cx);
                    }
                    return;
                }
                if target == Picker::MigrationDestination {
                    if let Some((index, field)) = view.migration_picker.take()
                        && view.migration_destinations.get(&index) == Some(&field)
                        && let Ok(Some(path)) =
                            result.map(|paths| paths.and_then(|paths| paths.into_iter().next()))
                    {
                        field.update(cx, |field, cx| {
                            field.set(path.to_string_lossy().into_owned(), cx)
                        });
                        cx.notify();
                    }
                    return;
                }
                if target == Picker::WatchFolders {
                    match result {
                        Ok(Some(paths)) if !paths.is_empty() => {
                            view.send(Command::SaveWatchFolders(paths), cx)
                        }
                        Err(error) => {
                            view.error = Some(error);
                            cx.notify();
                        }
                        _ => {}
                    }
                    return;
                }
                let result = result.map(|paths| paths.and_then(|paths| paths.into_iter().next()));
                if target == Picker::DefaultFolder {
                    match result {
                        Ok(Some(path)) => view.save_default_folder(Some(path), cx),
                        Ok(None) => return,
                        Err(error) => view.folder_error = Some(error),
                    }
                    cx.notify();
                    return;
                }
                let Some(draft) = &mut view.draft else {
                    return;
                };
                if Some(draft.revision) != revision || draft.submitting {
                    return;
                }
                match result {
                    Ok(Some(path)) if directory && path.to_str().is_some() => {
                        draft.error = None;
                        view.set_destination(Some(&path), cx);
                    }
                    Ok(Some(_)) if directory => {
                        draft.error = Some("Download folder must be valid UTF-8".into());
                    }
                    Ok(Some(path)) if is_torrent(&path) => {
                        view.clear_file_search(cx);
                        view.set_file(path);
                    }
                    Ok(Some(_)) => draft.error = Some("Choose a .torrent file".into()),
                    Ok(None) => {}
                    Err(error) => draft.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn prepare(&mut self, source: Source) {
        let draft = self.draft.as_mut().unwrap();
        draft.requested_magnet = match &source {
            Source::Magnet(link) => Some(link.clone()),
            Source::File(_) => None,
        };
        draft.error = None;
        draft.preview_started = Instant::now();
        draft.previewing = self
            .commands
            .send(Command::Prepare(draft.revision, source))
            .is_ok();
        if !draft.previewing {
            draft.error = Some("Transfer engine is unavailable".into());
        }
    }

    fn preview_magnet(&mut self, cx: &mut Context<Self>) {
        let link = self.magnet.read(cx).text.trim().to_owned();
        let Some(draft) = &mut self.draft else {
            return;
        };
        if draft.submitting {
            return;
        }
        if link.starts_with("magnet:?") {
            self.reset_preview();
            self.clear_file_search(cx);
            self.prepare(Source::Magnet(link));
        } else {
            draft.error = Some("Enter a magnet link beginning with magnet:?".into());
        }
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let destination = self.entered_destination(cx);
        let Some(draft) = &mut self.draft else {
            return;
        };
        if draft.submitting || draft.previewing {
            return;
        }
        if draft.mode == AddMode::Magnet && !draft.start_immediately && draft.files.is_empty() {
            self.preview_magnet(cx);
            return;
        }
        let link = self.magnet.read(cx).text.trim();
        let use_magnet = draft.mode == AddMode::Magnet && draft.start_immediately;
        if use_magnet && !link.starts_with("magnet:?") {
            draft.error = Some("Enter a magnet link beginning with magnet:?".into());
        } else if !use_magnet && draft.files.is_empty() {
            draft.error = Some(
                if draft.mode == AddMode::File {
                    "Choose a valid torrent file"
                } else {
                    "Get the file list again or choose Start immediately"
                }
                .into(),
            );
        } else if !draft.files.is_empty() && draft.files.len() == draft.skipped.len() {
            draft.error = Some("Select at least one file".into());
        } else if let Some(destination) = destination {
            draft.error = None;
            draft.submitting = self
                .commands
                .send(Command::Add {
                    revision: draft.revision,
                    magnet: use_magnet.then(|| link.to_owned()),
                    destination,
                    start_paused: draft.start_paused,
                    skipped: draft.skipped.iter().copied().collect(),
                })
                .is_ok();
            if !draft.submitting {
                draft.error = Some("Transfer engine is unavailable".into());
            }
        } else {
            draft.error = Some("Choose a download folder or enter an absolute path".into());
        }
        cx.notify();
    }

    fn visible_rows(&self) -> Vec<&Transfer> {
        let mut rows: Vec<_> = self
            .transfers
            .iter()
            .filter(|row| {
                let options = self.management.options.get(&row.id);
                self.filter.matches(row, options) && self.matches_query(row, options)
            })
            .collect();
        match self.sort {
            SortBy::Recent => rows.sort_unstable_by_key(|row| Reverse(row.id)),
            SortBy::Name => {
                rows.sort_by_cached_key(|row| (row.name.to_lowercase(), Reverse(row.id)))
            }
            SortBy::Progress => rows.sort_unstable_by(|a, b| {
                b.progress
                    .total_cmp(&a.progress)
                    .then_with(|| b.id.cmp(&a.id))
            }),
            SortBy::Rate => rows.sort_unstable_by_key(|row| {
                (
                    Reverse(i64::from(row.download_rate) + i64::from(row.upload_rate)),
                    Reverse(row.id),
                )
            }),
            SortBy::Queue => {}
        }
        rows
    }

    fn matches_query(&self, row: &Transfer, options: Option<&TransferOptions>) -> bool {
        if let Some(category) = self.query.strip_prefix("category:") {
            LabelKind::Category.matches(options, category.trim())
        } else if let Some(tag) = self.query.strip_prefix("tag:") {
            LabelKind::Tag.matches(options, tag.trim())
        } else {
            self.query.is_empty()
                || row.name.to_lowercase().contains(&self.query)
                || options.is_some_and(|o| {
                    o.category.to_lowercase().contains(&self.query)
                        || o.tags.to_lowercase().contains(&self.query)
                })
        }
    }

    fn sample_rates(&mut self, transfers: &[Transfer]) {
        let now = Instant::now();
        let mut previous = std::mem::replace(
            &mut self.download_history,
            HashMap::with_capacity(transfers.len()),
        );
        for row in transfers {
            let mut history = previous.remove(&row.id).unwrap_or_default();
            while history
                .front()
                .is_some_and(|&(at, _)| now - at > RATE_WINDOW)
            {
                history.pop_front();
            }
            if row.download_rate > 0 {
                history.push_back((now, row.download_rate));
            }
            self.download_history.insert(row.id, history);
        }
        if self
            .last_rate_sample
            .is_some_and(|last| now - last < RATE_INTERVAL)
        {
            return;
        }
        self.last_rate_sample = Some(now);
        for (history, rate) in self
            .traffic_history
            .iter_mut()
            .zip(traffic_rates(transfers))
        {
            if history.len() == RATE_SAMPLES {
                history.pop_front();
            }
            history.push_back(rate);
        }
    }

    fn reset_list_scroll(&self) {
        self.list_scroll.set_offset(gpui::Point::default());
        self.narrow_scroll.set_offset(gpui::Point::default());
        self.virtual_list.scroll_to(ListOffset::default());
    }

    fn set_library_filter(&mut self, filter: LibraryFilter, cx: &mut Context<Self>) {
        self.filter = filter;
        self.reset_list_scroll();
        self.sync_inspector();
        cx.notify();
    }

    fn select_relative(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.visible_rows();
        if rows.is_empty() {
            return;
        }
        let index = rows
            .iter()
            .position(|row| Some(row.id) == self.selected)
            .unwrap_or(0);
        let next = if down {
            (index + 1).min(rows.len() - 1)
        } else {
            index.saturating_sub(1)
        };
        let virtualized = rows.len() > VIRTUAL_ROW_THRESHOLD;
        self.selected = Some(rows[next].id);
        self.sync_inspector();
        if virtualized {
            self.virtual_list.scroll_to_reveal_item(next);
        } else if window.viewport_size().width < px(732.) && !self.preferences.collapsed {
            if let Some(row) = self.list_scroll.bounds_for_item(next) {
                let viewport = self.narrow_scroll.bounds();
                let mut offset = self.narrow_scroll.offset();
                if row.top() < viewport.top() {
                    offset.y += viewport.top() - row.top();
                } else if row.bottom() > viewport.bottom() {
                    offset.y -= row.bottom() - viewport.bottom();
                }
                self.narrow_scroll.set_offset(offset);
            }
        } else {
            self.list_scroll.scroll_to_item(next);
        }
        window.focus(&self.rows_focus);
        cx.notify();
    }

    fn send(&mut self, command: Command, cx: &mut Context<Self>) {
        self.error = self
            .commands
            .send(command)
            .err()
            .map(|_| "Transfer engine is unavailable".into());
        cx.notify();
    }

    fn open_transfer(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected != Some(id) || !self.inspector_open {
            self.inspector_scroll.set_offset(Point::default());
            self.file_priority_open = None;
        }
        self.selected = Some(id);
        self.inspector_open = true;
        if window.viewport_size().width < px(732.) {
            self.traffic_open = false;
        }
        self.sync_inspector();
        window.focus(&self.rows_focus);
        cx.notify();
    }

    fn close_inspector(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.inspector_open = false;
        self.file_priority_open = None;
        self.sync_inspector();
        if self.visible_rows().is_empty() {
            window.focus(&self.focus);
        } else {
            window.focus(&self.rows_focus);
        }
        cx.notify();
    }

    fn set_keyboard_focus(&mut self, keyboard: bool, cx: &mut Context<Self>) {
        if self.keyboard_focus != keyboard {
            self.keyboard_focus = keyboard;
            cx.notify();
        }
    }

    fn set_pane_size(&mut self, pane: ResizablePane, value: Pixels, cx: &mut Context<Self>) {
        let (current, minimum, maximum) = match pane {
            ResizablePane::Sidebar => (&mut self.sidebar_width, 157., 320.),
            ResizablePane::InspectorWidth => (&mut self.inspector_width, 245., 500.),
            ResizablePane::InspectorHeight => (&mut self.inspector_height, 148., 650.),
        };
        let value = Some(value.clamp(px(minimum), px(maximum)));
        if *current != value {
            *current = value;
            cx.notify();
        }
    }

    fn resize_grip(
        &self,
        pane: ResizablePane,
        value: Pixels,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let label = match pane {
            ResizablePane::Sidebar => "Resize sidebar",
            _ => "Resize transfer details",
        };
        let grip = div()
            .id(("resize-pane", pane as usize))
            .absolute()
            .flex()
            .items_center()
            .justify_center()
            .hover(move |el| el.bg(palette.select))
            .when(palette.keyboard_focus, |el| {
                el.focus(move |el| el.bg(palette.hover))
            })
            .tab_index(0)
            .tooltip(make_tooltip(label, palette))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event: &gpui::MouseDownEvent, _, cx| {
                    view.resize_drag = Some((pane, value, event.position));
                    cx.stop_propagation();
                }),
            )
            .on_key_down(cx.listener(move |view, event: &gpui::KeyDownEvent, _, cx| {
                let delta = match (pane, event.keystroke.key.as_str()) {
                    (ResizablePane::Sidebar, "right")
                    | (ResizablePane::InspectorWidth, "left")
                    | (ResizablePane::InspectorHeight, "up") => px(16.),
                    (ResizablePane::Sidebar, "left")
                    | (ResizablePane::InspectorWidth, "right")
                    | (ResizablePane::InspectorHeight, "down") => px(-16.),
                    _ => return,
                };
                view.set_pane_size(pane, value + delta, cx);
                cx.stop_propagation();
            }));
        if matches!(pane, ResizablePane::InspectorHeight) {
            grip.top_0()
                .left_0()
                .right_0()
                .h(px(8.))
                .cursor_ns_resize()
                .child(
                    div()
                        .w(px(28.))
                        .h(px(2.))
                        .rounded_full()
                        .bg(palette.outline),
                )
        } else {
            grip.top_0()
                .bottom_0()
                .w(px(8.))
                .cursor_ew_resize()
                .when(matches!(pane, ResizablePane::Sidebar), |el| el.right_0())
                .when(matches!(pane, ResizablePane::InspectorWidth), |el| {
                    el.left_0()
                })
                .child(
                    div()
                        .w(px(2.))
                        .h(px(28.))
                        .rounded_full()
                        .bg(palette.outline),
                )
        }
    }

    fn delete_files(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.transfers.iter().find(|row| row.id == id) else {
            return;
        };
        let detail = format!(
            "Delete all files and partial downloads belonging to “{}” in {}? This cannot be undone.",
            row.name, row.destination
        );
        let answer = window.prompt(
            PromptLevel::Warning,
            "Delete downloaded files?",
            Some(&detail),
            &[
                PromptButton::cancel("Cancel"),
                PromptButton::new("Delete Files"),
            ],
            cx,
        );
        cx.spawn_in(window, async move |view, cx| {
            if answer.await == Ok(1) {
                let _ = view.update(cx, |view, cx| view.send(Command::Remove(id, true), cx));
            }
        })
        .detach();
    }

    fn dropped(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        let mut torrents = paths
            .paths()
            .iter()
            .filter(|path| is_torrent(path))
            .cloned();
        if let Some(path) = torrents.next() {
            if self.draft.as_ref().is_some_and(|draft| !draft.submitting) {
                self.clear_file_search(cx);
                self.set_file(path);
                window.focus(&self.focus);
            } else {
                self.begin_add(Some(Source::File(path)), window, cx);
            }
            self.open_queue.extend(torrents.map(Source::File));
        } else if let Some(draft) = &mut self.draft {
            draft.error = Some("Drop a .torrent file".into());
        } else {
            self.error = Some("Drop a .torrent file".into());
        }
        cx.notify();
    }

    fn set_destination(&self, path: Option<&Path>, cx: &mut Context<Self>) {
        let text = path.and_then(Path::to_str).unwrap_or_default().to_owned();
        self.destination.update(cx, |field, cx| field.set(text, cx));
    }

    fn check_destination_space(&mut self, cx: &mut Context<Self>) {
        let entered = self.entered_destination(cx);
        if let Some(draft) = &mut self.draft
            && let Some(command) = draft.space.request(entered, &mut self.revision)
        {
            self.send(command, cx);
        }
    }

    fn entered_destination(&self, cx: &Context<Self>) -> Option<PathBuf> {
        absolute_folder(&self.destination.read(cx).text)
    }

    fn clear_file_search(&self, cx: &mut Context<Self>) {
        self.file_search
            .update(cx, |field, cx| field.set(String::new(), cx));
    }

    fn save_preferences(&mut self, cx: &mut Context<Self>) {
        self.send(Command::SavePreferences(self.preferences.clone()), cx);
    }

    fn fill_default_folder(&self, cx: &mut Context<Self>) {
        let path = self.preferences.download_folder();
        let text = path
            .as_deref()
            .and_then(Path::to_str)
            .unwrap_or_default()
            .to_owned();
        self.default_folder_field
            .update(cx, |field, cx| field.set(text, cx));
    }

    fn save_default_folder(&mut self, folder: Option<PathBuf>, cx: &mut Context<Self>) {
        if !self.folder_saving {
            self.folder_error = None;
            self.folder_saving = self
                .commands
                .send(Command::SaveDefaultFolder(folder))
                .is_ok();
            if !self.folder_saving {
                self.folder_error = Some("Settings storage is unavailable".into());
            }
            cx.notify();
        }
    }

    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        if self.draft.is_none() && self.editor.is_none() {
            self.preferences.collapsed = !self.preferences.collapsed;
            self.save_preferences(cx);
        }
    }

    fn show_settings(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.draft.is_some() || self.editor.is_some() {
            return;
        }
        self.settings = open;
        self.web_password = None;
        if !open {
            self.default_folder_space = SpaceCheck::default();
            self.close_network_choices(cx);
        }
        self.sort_open = false;
        self.sync_inspector();
        if open {
            for form in &mut self.settings_forms {
                if !form.as_ref().is_some_and(Editor::busy) {
                    *form = None;
                }
            }
            self.settings_section = None;
            self.settings_scroll.set_offset(Point::default());
            self.folder_error = None;
            self.fill_default_folder(cx);
            window.focus(&self.focus);
        } else {
            window.focus(&self.search.read(cx).focus);
        }
        cx.notify();
    }

    fn inspected_row<'a>(&self, filter_rows: &[&'a Transfer]) -> Option<&'a Transfer> {
        filter_rows
            .iter()
            .find(|row| Some(row.id) == self.selected)
            .or_else(|| filter_rows.first())
            .copied()
    }

    fn sync_inspector(&mut self) {
        let rows = self.visible_rows();
        let row = self
            .inspected_row(&rows)
            .filter(|_| self.inspector_open && !self.settings);
        let shown = row.map(|row| row.id);
        let id = row
            .filter(|_| self.inspector_tab == InspectorTab::Files)
            .map(|row| row.id);
        let live = row.and_then(|row| match self.inspector_tab {
            InspectorTab::Overview => Some(LiveInspector::Overview(row.id)),
            InspectorTab::Peers => Some(LiveInspector::Peers(row.id)),
            InspectorTab::Trackers => Some(LiveInspector::Trackers(row.id)),
            _ => None,
        });
        if self.shown_inspector_id != shown {
            self.shown_inspector_id = shown;
            self.inspector_scroll.set_offset(Point::default());
        }
        if self.inspected_id != id {
            self.inspected_id = id;
            self.inspected_files = None;
            self.inspector_item_limit = FILE_PAGE_SIZE;
            let _ = self.commands.send(Command::InspectFiles(id));
        }
        if self.live_inspector != live {
            self.live_inspector = live;
            self.live_details = None;
            let _ = self.commands.send(Command::InspectLive(live));
        }
    }

    fn sidebar(
        &self,
        palette: Palette,
        width: gpui::Pixels,
        pane_width: Pixels,
        wrapped: bool,
        cx: &Context<Self>,
    ) -> Div {
        let collapsed = self.preferences.collapsed;
        let mut counts = [0; FILTERS.len()];
        for transfer in &self.transfers {
            for (index, count) in counts.iter_mut().enumerate() {
                *count += usize::from(LibraryFilter::matches_status(index, transfer));
            }
        }
        let toggle = || {
            nav_icon(
                "toggle-sidebar",
                if collapsed {
                    "panel-left-open"
                } else {
                    "panel-left-close"
                },
                if collapsed {
                    "Expand sidebar"
                } else {
                    "Collapse sidebar for Focus mode"
                },
                palette,
            )
            .when(collapsed, |el| el.bg(palette.select))
            .on_click(cx.listener(|view, _, _, cx| view.toggle_sidebar(cx)))
        };
        let brand = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .when(collapsed, |el| el.flex_col())
            .when(!wrapped, |el| el.mb_1())
            .child(img(BRAND).size(px(32.)).flex_none())
            .when(!collapsed, |el| {
                el.child(self.heading("fero", 22.).ml(px(2.)).mr_auto())
            })
            .when(!wrapped, |el| el.justify_between())
            .child(toggle());
        let settings = if collapsed {
            nav_icon("settings", "settings", "Settings", palette).w_full()
        } else {
            control("settings", palette)
                .px_2()
                .h(px(34.))
                .gap_2()
                .text_size(px(12.))
                .child(icon("settings", palette.quiet, 16.))
                .child("Settings")
        }
        .on_click(cx.listener(|view, _, window, cx| view.show_settings(true, window, cx)));
        let route = &self.management.active_network;
        let route_ink = if self.management.network_problem.is_some() {
            palette.danger
        } else {
            palette.accent_ink
        };

        let sidebar = div()
            .id("filters")
            .flex()
            .flex_none()
            .gap_2()
            .bg(palette.paper)
            .when(wrapped, |el| {
                el.flex_row()
                    .flex_wrap()
                    .items_center()
                    .w(width)
                    .px(px(11.))
                    .py(px(9.))
            })
            .when(!wrapped, |el| {
                el.w(pane_width)
                    .flex_col()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(if width < px(732.) {
                        5.
                    } else if collapsed || width < px(1116.) {
                        9.
                    } else {
                        13.
                    }))
                    .pt(px(13.))
                    .pb_2()
            })
            .when(!wrapped, |el| el.child(brand))
            .when(!wrapped && !collapsed, |el| {
                el.child(
                    div()
                        .px_2()
                        .font_family(MONO_FONT)
                        .text_size(px(10.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.quiet)
                        .child("STATUS"),
                )
            })
            .child(
                div()
                    .flex()
                    .gap(px(4.))
                    .when(wrapped, |el| el.flex_row().flex_wrap().w_full())
                    .when(!wrapped, |el| el.flex_col().flex_none())
                    .children(FILTER_ORDER.map(|index| {
                        let id = ("filter", index);
                        let active = self.filter == LibraryFilter::Status(index);
                        let state_ink = state_color(FILTERS[index], palette);
                        let icon_palette = if active {
                            Palette {
                                quiet: if wrapped { palette.paper } else { palette.ink },
                                ..tab_palette(palette, wrapped)
                            }
                        } else {
                            Palette {
                                quiet: state_ink,
                                ..palette
                            }
                        };
                        let item = if collapsed {
                            nav_icon(id, FILTER_ICONS[index], FILTERS[index], icon_palette)
                                .h(px(36.))
                                .rounded(px(12.))
                        } else {
                            control(id, icon_palette)
                                .flex_none()
                                .px(px(if wrapped { 7. } else { 10. }))
                                .gap_2()
                                .h(px(if wrapped { 31. } else { 34. }))
                                .when(!wrapped, |el| el.rounded(px(12.)))
                                .when(wrapped, |el| el.bg(palette.field))
                                .text_size(px(12.))
                                .child(icon(FILTER_ICONS[index], icon_palette.quiet, 16.))
                                .child(div().flex_1().child(FILTER_LABELS[index]))
                                .child(
                                    div()
                                        .font_family(MONO_FONT)
                                        .text_size(px(11.))
                                        .text_color(icon_palette.quiet)
                                        .child(counts[index].to_string()),
                                )
                        };
                        item.when(active, |el| {
                            el.bg(if wrapped { palette.ink } else { palette.rail })
                                .text_color(if wrapped { palette.paper } else { palette.ink })
                                .font_weight(FontWeight::BOLD)
                        })
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.set_library_filter(LibraryFilter::Status(index), cx);
                        }))
                    })),
            )
            .when(!collapsed, |el| {
                el.children(
                    [LabelKind::Category, LabelKind::Tag]
                        .into_iter()
                        .filter_map(|kind| self.sidebar_labels(kind, palette, wrapped, cx)),
                )
            })
            .when(!wrapped, |el| el.child(div().flex_1()))
            .when(!wrapped && !collapsed, |el| {
                el.child(
                    control("route-status", palette)
                        .bg(palette.rail)
                        .rounded(px(14.))
                        .p_2()
                        .gap_2()
                        .child(icon("settings", route_ink, 16.))
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::BOLD)
                                        .truncate()
                                        .child(settings::network_route_text(route)),
                                )
                                .child(
                                    quiet(
                                        if self.management.network_problem.is_some() {
                                            "Route unavailable".into()
                                        } else if route.listen_port == 0 {
                                            "Automatic port".into()
                                        } else {
                                            format!("Port {}", route.listen_port)
                                        },
                                        palette,
                                    )
                                    .font_family(MONO_FONT)
                                    .text_size(px(10.))
                                    .truncate(),
                                ),
                        )
                        .on_click(cx.listener(|view, _, window, cx| {
                            view.open_settings_section(SettingsSection::Network, window, cx);
                        })),
                )
            })
            .when(wrapped && !self.selecting, |el| {
                el.child(self.sort_control(palette, true, cx))
                    .when(!self.transfers.is_empty(), |el| {
                        el.child(self.selection_mode_button(palette, cx))
                    })
                    .child(toggle())
            })
            .child(settings);
        div()
            .relative()
            .flex()
            .flex_none()
            .min_h_0()
            .child(sidebar)
            .when(!wrapped && !collapsed && palette.interactive, |el| {
                el.child(self.resize_grip(ResizablePane::Sidebar, pane_width, palette, cx))
            })
    }

    fn sidebar_labels(
        &self,
        kind: LabelKind,
        palette: Palette,
        wrapped: bool,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let tags = kind == LabelKind::Tag;
        let section = if tags { "Tags" } else { "Categories" };
        let mut entries = kind
            .counts(
                self.transfers
                    .iter()
                    .filter_map(|row| self.management.options.get(&row.id)),
            )
            .peekable();
        entries.peek()?;
        Some(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap_1()
                .when(wrapped, |el| el.w_full())
                .child(
                    div()
                        .px_2()
                        .font_family(MONO_FONT)
                        .text_size(px(10.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.quiet)
                        .child(section),
                )
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .when(tags || wrapped, |el| el.flex_wrap())
                        .when(!tags && !wrapped, |el| el.flex_col())
                        .children(entries.map(|(key, name, count)| {
                            let id = gpui::SharedString::from(format!("{section}:{key}"));
                            let label = if tags {
                                format!("#{name}")
                            } else {
                                name.to_owned()
                            };
                            let filter = LibraryFilter::Label(kind, key);
                            let active = self.filter == filter;
                            control(id, palette)
                                .min_w_0()
                                .max_w_full()
                                .gap_2()
                                .px_2()
                                .h(px(if tags { 28. } else { 34. }))
                                .text_size(px(12.))
                                .when(!tags, |el| {
                                    el.rounded(px(12.)).child(icon(
                                        "folder-open",
                                        palette.quiet,
                                        16.,
                                    ))
                                })
                                .when(active, |el| {
                                    el.bg(palette.select).font_weight(FontWeight::BOLD)
                                })
                                .tooltip(make_tooltip(label.clone(), palette))
                                .child(div().min_w_0().flex_1().truncate().child(label))
                                .child(
                                    div()
                                        .flex_none()
                                        .font_family(MONO_FONT)
                                        .text_size(px(11.))
                                        .text_color(palette.quiet)
                                        .child(count.to_string()),
                                )
                                .on_click(cx.listener(move |view, _, _, cx| {
                                    let filter = if view.filter == filter {
                                        LibraryFilter::ALL
                                    } else {
                                        filter.clone()
                                    };
                                    view.set_library_filter(filter, cx);
                                }))
                        })),
                ),
        )
    }

    fn library_toolbar(
        &self,
        palette: Palette,
        toolbar_width: Pixels,
        wrapped: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let compact = toolbar_width < px(640.);
        let icon_only = toolbar_width < px(400.) || wrapped;
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap_2()
            .when(wrapped, |el| el.child(img(BRAND).size(px(30.)).flex_none()))
            .child(
                field_box(palette)
                    .id("search-frame")
                    .rounded_full()
                    .flex()
                    .flex_1()
                    .min_w(px(100.))
                    .items_center()
                    .gap(px(10.))
                    .px(px(14.))
                    .min_h(px(40.))
                    .bg(palette.rail)
                    .child(icon("magnifier", palette.quiet, 16.))
                    .when(
                        palette.keyboard_focus && self.search.read(cx).focus.is_focused(window),
                        |el| el.border_color(palette.focus_ring),
                    )
                    .when(palette.interactive, |el| {
                        el.child(div().flex_1().min_w_0().child(self.search.clone()))
                    })
                    .when(!palette.interactive, |el| {
                        let search = &self.search.read(cx).text;
                        let text = if search.is_empty() {
                            "Search transfers"
                        } else {
                            search
                        };
                        el.child(quiet(text.to_owned(), palette).truncate())
                    })
                    .when(!compact, |el| {
                        el.child(
                            quiet(
                                if cfg!(target_os = "macos") {
                                    "⌘ F"
                                } else {
                                    "Ctrl F"
                                },
                                palette,
                            )
                            .flex_none()
                            .font_family(MONO_FONT)
                            .text_size(px(10.)),
                        )
                    }),
            )
            .when(!wrapped, |el| {
                el.child(self.sort_control(palette, compact, cx))
                    .when(!self.transfers.is_empty(), |el| {
                        el.child(self.selection_mode_button(palette, cx))
                    })
            })
            .child(
                button(
                    "open-add",
                    if icon_only {
                        div().child(icon("add", palette.on_accent, 17.))
                    } else {
                        icon_label("add", "Add Torrent", palette.on_accent)
                    },
                    palette,
                    true,
                )
                .h(px(40.))
                .flex_none()
                .when(icon_only, |el| el.w(px(40.)).px_0())
                .tooltip(make_tooltip("Add Torrent", palette))
                .on_click(cx.listener(|view, _, window, cx| view.begin_add(None, window, cx))),
            )
    }

    fn library(
        &self,
        rows: &[&Transfer],
        palette: Palette,
        list_width: Pixels,
        scroll_workspace: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let width = window.viewport_size().width;
        let narrow = width < px(732.);
        let name_width = (list_width
            - px(26. + 36. + ROW_STATE_WIDTH + ROW_PROGRESS_WIDTH + ROW_RATE_WIDTH))
        .max(px(0.));
        let columns = (!self.selecting && name_width >= px(100.)).then_some(name_width);
        let row_palette = Palette {
            keyboard_focus: palette.keyboard_focus && self.rows_focus.is_focused(window),
            ..palette
        };
        let row_tab = self
            .selected
            .filter(|id| rows.iter().any(|row| row.id == *id))
            .or_else(|| rows.first().map(|row| row.id));
        let virtualized = rows.len() > VIRTUAL_ROW_THRESHOLD;
        div()
            .id("library")
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .when(scroll_workspace, |el| el.flex_none())
            .when(!scroll_workspace, |el| el.flex_1())
            .px(px(library_inset(width)))
            .pt(px(if narrow { 4. } else { 0. }))
            .pb_2()
            .when(columns.is_some() && !rows.is_empty(), |el| el.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .min_h(px(30.))
                    .px(px(13.))
                    .gap_3()
                    .font_family(MONO_FONT)
                    .text_size(px(10.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.quiet)
                    .child(div().flex_1().child("NAME"))
                    .child(div().w(px(ROW_STATE_WIDTH)).flex_none().child("STATE"))
                    .child(div().w(px(ROW_PROGRESS_WIDTH)).flex_none().child("PROGRESS"))
                    .child(
                        div()
                            .w(px(ROW_RATE_WIDTH))
                            .flex_none()
                            .text_right()
                            .child("RATE · ETA"),
                    )
            ))
            .child(
                div()
                    .id("rows")
                    .min_h_0()
                    .when(palette.interactive && !rows.is_empty(), |el| {
                        el.track_focus(&self.rows_focus)
                    })
                    .key_context("FeroRows")
                    .on_key_down(cx.listener(|view, event: &gpui::KeyDownEvent, window, cx| {
                        match event.keystroke.key.as_str() {
                            "up" => view.select_relative(false, window, cx),
                            "down" => view.select_relative(true, window, cx),
                            "space" if view.selecting && view.rows_focus.is_focused(window) => {
                                if let Some(id) =
                                    view.inspected_row(&view.visible_rows()).map(|row| row.id)
                                    && !view.bulk_selection.insert(id)
                                {
                                    view.bulk_selection.remove(&id);
                                }
                                cx.notify();
                            }
                            _ => return,
                        }
                        cx.stop_propagation();
                    }))
                    .when(scroll_workspace, |el| el.flex_none())
                    .when(!scroll_workspace, |el| el.flex_1())
                    .when(!virtualized && !scroll_workspace, |el| {
                        el.overflow_y_scroll()
                    })
                    .track_scroll(&self.list_scroll)
                    .flex()
                    .flex_col()
                    .gap_1()
                    .when(rows.is_empty(), |el| {
                        let fresh = self.transfers.is_empty();
                        let (title, help) = if fresh {
                            (
                                "Nothing to carry yet",
                                "Paste a magnet link, drop a .torrent file anywhere on this window, or bring over a qBittorrent library.",
                            )
                        } else {
                            (
                                "No transfers match",
                                if self.query.is_empty() {
                                    "There are no transfers that match this filter."
                                } else {
                                    "Try a different search or clear the filter."
                                },
                            )
                        };
                        el.child(reveal(
                            div()
                                .flex()
                                .flex_1()
                                .flex_col()
                                .justify_center()
                                .items_center()
                                .text_center()
                                .gap_3()
                                .rounded(px(22.))
                                .bg(palette.rail)
                                .py_6()
                                .px_4()
                                .when(fresh, |el| el.child(
                                    div().flex().flex_col().gap_1().children(
                                        [[true, false, true, false, false, true], [false, true, false, true, true, false]]
                                            .map(|row| div().flex().gap_1().children(row.map(|filled| {
                                                div().size(px(14.)).rounded(px(3.))
                                                    .bg(if filled { palette.accent } else { palette.field })
                                            }))),
                                    ),
                                ))
                                .child(self.heading(title, 23.))
                                .child(div().max_w(px(312.)).text_sm().text_color(palette.quiet).child(help))
                                .child(
                                    div().flex().flex_wrap().justify_center().gap_2()
                                    .when(fresh, |el| el
                                        .child(button("empty-add", icon_label("add", "Add Torrent", palette.on_accent), palette, true)
                                            .on_click(cx.listener(|view, _, window, cx| view.begin_add(None, window, cx))))
                                        .child(button("empty-import", icon_label("arrow-down", "Import from qBittorrent", palette.quiet), palette, false)
                                            .on_click(cx.listener(|view, _, window, cx| {
                                                view.open_settings_section(SettingsSection::Import, window, cx);
                                            }))))
                                    .when(!fresh && !self.query.is_empty(), |el| el
                                        .child(button("clear-search", icon_label("close", "Clear search", palette.quiet), palette, false)
                                            .on_click(cx.listener(|view, _, window, cx| {
                                                view.search.update(cx, |field, cx| {
                                                    field.set(String::new(), cx)
                                                });
                                                window.focus(&view.search.read(cx).focus);
                                            }))))
                                    .when(!fresh && self.filter != LibraryFilter::ALL, |el| el
                                        .child(button("clear-filter", icon_label("list", "Clear filter", palette.quiet), palette, false)
                                            .on_click(cx.listener(|view, _, window, cx| {
                                                view.set_library_filter(LibraryFilter::ALL, cx);
                                                window.focus(&view.focus);
                                            })))),
                                ),
                            ("empty-library-in", usize::from(fresh)),
                            palette.motion,
                        ))
                    })
                    .when(!virtualized, |el| {
                        el.children(rows.iter().map(|row| {
                            self.row(row, row_tab == Some(row.id), columns, row_palette, cx)
                        }))
                    })
                    .when(virtualized, |el| {
                        let ids: Vec<_> = rows.iter().map(|row| row.id).collect();
                        let old_count = self.virtual_list.item_count();
                        if old_count != ids.len() {
                            self.virtual_list.splice(
                                old_count.min(ids.len())..old_count,
                                ids.len().saturating_sub(old_count),
                            );
                        }
                        let view = cx.entity().downgrade();
                        el.child(
                            gpui::list(self.virtual_list.clone(), move |index, _, app| {
                                let id = ids[index];
                                view.update(app, |view, cx| {
                                    div()
                                        .pb_1()
                                        .children(
                                            view.transfers.iter().find(|row| row.id == id).map(
                                                |row| {
                                                    view.row(
                                                        row,
                                                        row_tab == Some(id),
                                                        columns,
                                                        row_palette,
                                                        cx,
                                                    )
                                                },
                                            ),
                                        )
                                        .into_any_element()
                                })
                                .unwrap_or_else(|_| div().into_any_element())
                            })
                            .w_full()
                            .when(scroll_workspace, |list| {
                                list.h(window.viewport_size().height * 0.60)
                            })
                            .when(!scroll_workspace, |list| list.flex_1()),
                        )
                    }),
            )
    }

    fn sort_control(&self, palette: Palette, narrow: bool, cx: &Context<Self>) -> Div {
        let label = SortBy::OPTIONS
            .iter()
            .find(|(sort, _)| *sort == self.sort)
            .map_or("Sort", |(_, label)| *label);
        div()
            .relative()
            .flex_none()
            .child(
                button(
                    "sort-transfers",
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(quiet("Sort", palette))
                        .when(!narrow, |el| el.child(label)),
                    palette,
                    false,
                )
                .h(px(40.))
                .gap_2()
                .child(icon("alt-arrow-down", palette.quiet, 13.))
                .when(!self.sort_open, |el| {
                    el.tooltip(make_tooltip(format!("Sort transfers · {label}"), palette))
                })
                .on_click(cx.listener(|view, _, _, cx| {
                    if view.draft.is_none() {
                        view.sort_open = !view.sort_open;
                        cx.notify();
                    }
                })),
            )
            .when(self.sort_open, |el| {
                el.child(
                    deferred(
                        div()
                            .id("sort-options")
                            .absolute()
                            .right_0()
                            .top(relative(1.))
                            .occlude()
                            .mt_1()
                            .w(px(160.))
                            .rounded(px(14.))
                            .p_1()
                            .bg(palette.rail)
                            .shadow_md()
                            .children(SortBy::OPTIONS.into_iter().enumerate().map(
                                |(i, (sort, label))| {
                                    control(("sort-option", i), palette)
                                        .px_2()
                                        .py_1p5()
                                        .gap_2()
                                        .text_sm()
                                        .child(div().w(px(14.)).when(sort == self.sort, |el| {
                                            el.child(icon("check", palette.accent_ink, 14.))
                                        }))
                                        .child(label)
                                        .when(sort == self.sort, |el| el.bg(palette.select))
                                        .on_click(cx.listener(move |view, _, window, cx| {
                                            view.sort = sort;
                                            view.sort_open = false;
                                            view.reset_list_scroll();
                                            view.sync_inspector();
                                            window.focus(&view.rows_focus);
                                            cx.notify();
                                        }))
                                },
                            ))
                            .map(|menu| reveal(menu, "sort-in", palette.motion)),
                    )
                    .with_priority(1),
                )
            })
    }

    fn row(
        &self,
        row: &Transfer,
        selected: bool,
        name_width: Option<Pixels>,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let id = row.id;
        let bulk_checked = self.bulk_selection.contains(&id);
        let (transfer_rate, eta) = row_rate(row);
        let name = || {
            div()
                .min_w_0()
                .truncate()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(row.name.clone())
        };
        let category = self
            .management
            .options
            .get(&id)
            .map(|options| options.category.as_str())
            .filter(|category| !category.is_empty());
        let size_label = if row.size > 0 {
            quantity(row.size)
        } else {
            "—".into()
        };
        let state = || {
            div()
                .flex_none()
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(state_color(&row.state, palette))
                .child(icon_label(
                    FILTERS
                        .iter()
                        .position(|state| *state == row.state)
                        .map_or("clock-circle", |i| FILTER_ICONS[i]),
                    row.state.clone(),
                    state_color(&row.state, palette),
                ))
        };
        let rate_label = transfer_rate.map(|(direction, bytes)| {
            format!(
                "{} {}",
                if direction == "arrow-up" {
                    "↑"
                } else {
                    "↓"
                },
                rate(bytes)
            )
        });
        let meter = |height| {
            div()
                .flex_1()
                .min_w_0()
                .child(progress(row, height, palette, true))
        };
        let active = self.selected == Some(id) && !self.selecting;
        let highlighted = active || (!self.selecting && selected && self.inspector_open);
        div()
            .id(("row", id as usize))
            .flex()
            .flex_col()
            .flex_none()
            .justify_center()
            .gap_1()
            .px_3()
            .min_h(px(if self.preferences.compact { 48. } else { 61. }))
            .py(px(if self.preferences.compact { 5. } else { 8. }))
            .rounded(px(14.))
            .border_1()
            .border_color(gpui::transparent_black())
            .when(self.selecting && bulk_checked, |el| el.bg(palette.chrome))
            .hover(move |el| el.bg(palette.hover))
            .when(row.name.len() > 48, |el| {
                el.tooltip(make_tooltip(row.name.clone(), palette))
            })
            .when(highlighted, |el| el.bg(palette.select))
            .when(selected && palette.keyboard_focus, |el| {
                el.border_color(palette.focus_ring)
            })
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, window, cx| {
                if view.selecting {
                    if !view.bulk_selection.insert(id) {
                        view.bulk_selection.remove(&id);
                    }
                    view.selected = Some(id);
                    view.sync_inspector();
                    window.focus(&view.rows_focus);
                    cx.notify();
                } else {
                    view.open_transfer(id, window, cx);
                }
            }))
            .when_some(name_width, |el, width| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .w(width)
                                .flex_none()
                                .min_w_0()
                                .child(name().w(width).h(px(18.)).line_height(px(18.)))
                                .child(
                                    quiet(
                                        category.map_or_else(
                                            || size_label.clone(),
                                            |category| format!("{size_label} · {category}"),
                                        ),
                                        palette,
                                    )
                                    .font_family(MONO_FONT)
                                    .text_size(px(11.))
                                    .w(width)
                                    .truncate(),
                                ),
                        )
                        .child(state().w(px(ROW_STATE_WIDTH)))
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .gap_2()
                                .w(px(ROW_PROGRESS_WIDTH))
                                .child(meter(13.))
                                .child(
                                    div()
                                        .w(px(34.))
                                        .text_right()
                                        .font_family(MONO_FONT)
                                        .text_size(px(11.))
                                        .child(percent(row)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_none()
                                .w(px(ROW_RATE_WIDTH))
                                .items_end()
                                .font_family(MONO_FONT)
                                .text_size(px(11.))
                                .line_height(px(16.))
                                .child(rate_label.as_deref().unwrap_or("—").to_owned())
                                .when_some(eta.as_ref(), |el, eta| {
                                    el.child(quiet(eta.clone(), palette).text_size(px(11.)))
                                }),
                        ),
                )
            })
            .when(name_width.is_none(), |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .when(self.selecting, |el| {
                            el.child(checkmark(bulk_checked, palette))
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(name().flex_1())
                                        .child(state()),
                                )
                                .child(
                                    div().flex().items_center().gap_2().child(meter(6.)).child(
                                        quiet(percent(row), palette)
                                            .font_family(MONO_FONT)
                                            .text_size(px(11.)),
                                    ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .justify_between()
                                        .gap_2()
                                        .font_family(MONO_FONT)
                                        .child(quiet(size_label, palette).text_size(px(11.)))
                                        .child(
                                            quiet(
                                                match (rate_label, eta) {
                                                    (Some(rate), Some(eta)) => {
                                                        format!("{rate} · {eta}")
                                                    }
                                                    (Some(rate), None) => rate,
                                                    _ => "—".into(),
                                                },
                                                palette,
                                            )
                                            .text_size(px(11.)),
                                        ),
                                ),
                        ),
                )
            })
    }

    fn inspector(
        &self,
        row: Option<&Transfer>,
        palette: Palette,
        below: bool,
        width: Pixels,
        extent: Pixels,
        cx: &Context<Self>,
    ) -> Div {
        let split = below && width >= px(534.) && self.inspector_tab == InspectorTab::Overview;
        let inset = if width >= px(1116.) { 18. } else { 12. };
        let pane_width = if below {
            width
                - px(if width < px(732.) && self.preferences.collapsed {
                    53.
                } else {
                    0.
                })
        } else {
            extent
        };
        let pane_inner = pane_width - px(2. * inset + 16.);
        let panel_width = if split {
            pane_inner - (pane_inner * 0.35).max(px(175.)) - px(25.)
        } else {
            pane_inner
        };
        let frame = |pane: Stateful<Div>| {
            div()
                .relative()
                .flex()
                .flex_col()
                .flex_none()
                .min_w_0()
                .min_h_0()
                .when(below, |el| el.h(extent))
                .when(!below, |el| el.w(extent))
                .p_2()
                .child(reveal(pane, "inspector-in", palette.motion))
                .child(
                    nav_icon(
                        "close-inspector",
                        "close",
                        "Close transfer details",
                        palette,
                    )
                    .absolute()
                    .top(px(16.))
                    .right(px(15.))
                    .bg(palette.rail)
                    .on_click(cx.listener(|view, _, window, cx| view.close_inspector(window, cx))),
                )
                .when(palette.interactive, |el| {
                    let axis = if below {
                        ResizablePane::InspectorHeight
                    } else {
                        ResizablePane::InspectorWidth
                    };
                    el.child(self.resize_grip(axis, extent, palette, cx))
                })
        };
        let pane = div()
            .id("inspector")
            .flex()
            .flex_col()
            .px(px(inset))
            .pt(px(15.))
            .pb(px(19.))
            .bg(palette.rail)
            .rounded(px(20.))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.inspector_scroll);
        let Some(row) = row else {
            return frame(
                pane.gap(px(6.))
                    .pr(px(40.))
                    .child(self.heading("Overview", 20.))
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.quiet)
                            .child("Select a transfer to see its progress and controls."),
                    ),
            );
        };
        let id = row.id;
        let paused = row.paused || !row.error.is_empty();
        let destination = PathBuf::from(&row.destination);
        let (_, eta) = row_rate(row);
        let category = self.management.options.get(&id).map(|opts| &opts.category);
        let title = div()
            .min_w_0()
            .when(!split, |el| el.pr(px(24.)))
            .child(
                div()
                    .mb_1()
                    .font_family(MONO_FONT)
                    .text_size(px(10.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(state_color(&row.state, palette))
                    .child(match category.filter(|category| !category.is_empty()) {
                        Some(category) => {
                            format!("{} · {}", row.state.to_uppercase(), category.to_uppercase())
                        }
                        None => row.state.to_uppercase(),
                    }),
            )
            .child(
                self.heading(row.name.clone(), 22.)
                    .id("inspected-name")
                    .line_clamp(2)
                    .tooltip(make_tooltip(row.name.clone(), palette)),
            );
        let (pieces, stalled) = match &self.live_details {
            Some(LiveDetails::Overview(map_id, map, stalled)) if *map_id == id => {
                (map.as_ref().filter(|map| !map.cells.is_empty()), *stalled)
            }
            _ => (None, None),
        };
        let show_side_by_side = split;
        let downloaded = || {
            field_box(palette)
                .rounded(px(14.))
                .p_3()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(state_color(&row.state, palette))
                        .child(row.state.clone()),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_end()
                        .justify_between()
                        .gap_2()
                        .child(self.heading(percent(row), 36.).flex_none())
                        .child(
                            quiet(
                                if row.wanted > 0 {
                                    format!(
                                        "{} of {}",
                                        quantity(row.wanted - row.remaining),
                                        quantity(row.wanted),
                                    )
                                } else {
                                    "Size pending".into()
                                },
                                palette,
                            )
                            .font_family(MONO_FONT)
                            .pb_1()
                            .text_right()
                            .text_size(px(11.)),
                        ),
                )
                .child(progress(row, 6., palette, false))
                .child(
                    quiet(
                        eta.as_ref()
                            .map_or_else(|| "ETA —".into(), |eta| format!("{eta} left")),
                        palette,
                    )
                    .font_family(MONO_FONT),
                )
        };
        let details = || {
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .min_w_0()
                .when(!show_side_by_side, |el| el.child(downloaded()))
                .when_some(stalled, |el, reason| el.child(quiet(reason, palette)))
                .when_some(pieces, |el, map| {
                    el.child(download_pieces(map, panel_width, palette)).child(
                        div()
                            .flex()
                            .flex_wrap()
                            .justify_between()
                            .gap_2()
                            .child(quiet("Swarm availability", palette))
                            .child(
                                div()
                                    .font_family(MONO_FONT)
                                    .text_xs()
                                    .child(swarm_availability(map)),
                            ),
                    )
                })
                .when_some(self.download_history.get(&id), |el, history| {
                    el.child(download_chart(history, palette))
                })
                .child(
                    div().flex().gap_2().children(
                        [
                            ("Download", rate(row.download_rate.into())),
                            ("Upload", rate(row.upload_rate.into())),
                        ]
                        .into_iter()
                        .map(|(label, bytes)| {
                            field_box(palette)
                                .flex_1()
                                .min_w_0()
                                .rounded(px(12.))
                                .child(quiet(label, palette).text_size(px(11.)))
                                .child(
                                    div()
                                        .font_family(MONO_FONT)
                                        .font_weight(FontWeight::BOLD)
                                        .child(bytes),
                                )
                        }),
                    ),
                )
                .when(!row.error.is_empty(), |el| {
                    el.child(
                        div()
                            .border_l_2()
                            .border_color(palette.danger)
                            .p_2()
                            .bg(palette.hover)
                            .text_xs()
                            .text_color(palette.danger)
                            .child(row.error.clone()),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div().flex().gap_2().children(
                                [
                                    ("Peers", format!("{} of {}", row.peers, row.known_peers)),
                                    (
                                        "Ratio",
                                        if row.downloaded > 0 {
                                            format!(
                                                "{:.2}",
                                                row.uploaded as f64 / row.downloaded as f64
                                            )
                                        } else {
                                            "—".into()
                                        },
                                    ),
                                ]
                                .map(|(label, value)| {
                                    field_box(palette)
                                        .flex_1()
                                        .min_w_0()
                                        .rounded(px(12.))
                                        .child(quiet(label, palette).text_size(px(11.)))
                                        .child(
                                            div()
                                                .font_family(MONO_FONT)
                                                .font_weight(FontWeight::BOLD)
                                                .child(value),
                                        )
                                        .when(label == "Peers", |el| {
                                            let label =
                                                if row.seeds == 1 { "seed" } else { "seeds" };
                                            el.child(quiet(
                                                format!("{} {label}", row.seeds),
                                                palette,
                                            ))
                                        })
                                }),
                            ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .text_xs()
                                .min_w_0()
                                .child(div().text_color(palette.quiet).child("Save to"))
                                .child(
                                    field_box(palette)
                                        .px_2()
                                        .border_color(palette.line)
                                        .font_family(MONO_FONT)
                                        .text_size(px(11.))
                                        .min_w_0()
                                        .truncate()
                                        .child(row.destination.clone()),
                                ),
                        ),
                )
        };
        let actions = div()
            .grid()
            .grid_cols(2)
            .gap(px(6.))
            .mt_4()
            .child(
                button(
                    ("pause", id as usize),
                    if paused { "Resume" } else { "Pause" },
                    palette,
                    false,
                )
                .min_w(px(76.))
                .on_click(
                    cx.listener(move |view, _, _, cx| view.send(Command::Pause(id, !paused), cx)),
                ),
            )
            .child(
                quiet_button(("remove", id as usize), "Remove from Fero", palette).on_click(
                    cx.listener(move |view, _, window, cx| {
                        window.focus(&view.focus);
                        view.send(Command::Remove(id, false), cx);
                    }),
                ),
            )
            .child(
                button(
                    "transfer-stop",
                    icon_label("stop", "Stop", palette.quiet),
                    palette,
                    false,
                )
                .tooltip(make_tooltip("Stop and save progress", palette))
                .on_click(cx.listener(move |view, _, _, cx| view.send(Command::Stop(id), cx))),
            )
            .child(
                button(
                    "transfer-folder",
                    icon_label("folder-open", "Show folder", palette.quiet),
                    palette,
                    false,
                )
                .on_click(move |_, _, cx| cx.reveal_path(&destination)),
            )
            .when(row.has_metadata, |el| {
                el.child(
                    quiet_button(("delete", id as usize), "Delete Files…", palette)
                        .text_color(palette.danger)
                        .on_click(cx.listener(move |view, _, window, cx| {
                            view.delete_files(id, window, cx)
                        })),
                )
                .child(
                    quiet_button(("recheck", id as usize), "Force Recheck", palette).on_click(
                        cx.listener(move |view, _, _, cx| view.send(Command::Recheck(id), cx)),
                    ),
                )
            });
        let compact_tabs = panel_width < px(275.);
        let tabs = div()
            .flex()
            .p(px(2.))
            .rounded_full()
            .bg(palette.paper)
            .children(
                [
                    (InspectorTab::Overview, "Overview", "list"),
                    (InspectorTab::Files, "Files", "document"),
                    (InspectorTab::Peers, "Peers", "global"),
                    (InspectorTab::Trackers, "Trackers", "server"),
                ]
                .map(|(tab, label, symbol)| {
                    let active = self.inspector_tab == tab;
                    let ink = if active { palette.paper } else { palette.quiet };
                    control(
                        ("inspector-tab", tab as usize),
                        tab_palette(palette, active),
                    )
                    .flex_grow()
                    .justify_center()
                    .px(px(if compact_tabs { 2. } else { 5. }))
                    .gap(px(if compact_tabs { 2. } else { 4. }))
                    .h(px(30.))
                    .text_size(px(if compact_tabs { 10. } else { 12. }))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ink)
                    .child(icon(symbol, ink, if compact_tabs { 10. } else { 13. }))
                    .child(label)
                    .when(active, |el| el.bg(palette.ink))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.inspector_tab = tab;
                        view.file_priority_open = None;
                        view.inspector_scroll.set_offset(gpui::Point::default());
                        view.inspector_item_limit = FILE_PAGE_SIZE;
                        view.sync_inspector();
                        cx.notify();
                    }))
                }),
            );
        let panel = div()
            .min_w_0()
            .child(tabs)
            .child(reveal(
                div().mt_3().child(match self.inspector_tab {
                    InspectorTab::Overview => details(),
                    InspectorTab::Files => self.transfer_files(id, palette, cx),
                    InspectorTab::Peers => self.transfer_peers(id, panel_width, palette, cx),
                    InspectorTab::Trackers => self.transfer_trackers(row, paused, palette, cx),
                }),
                ("inspector-tab-in", self.inspector_tab as usize),
                palette.motion,
            ))
            .when(self.inspector_tab == InspectorTab::Overview, |el| {
                el.child(self.transfer_options(id, palette, cx))
            });
        frame(if split {
            pane.child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(25.))
                    .child(
                        div()
                            .w(gpui::relative(0.35))
                            .min_w(px(175.))
                            .child(title)
                            .when(show_side_by_side, |el| {
                                el.child(div().mt_3().child(downloaded()))
                            })
                            .child(actions),
                    )
                    .child(div().flex_1().min_w_0().child(panel)),
            )
        } else {
            pane.child(div().mb_3().child(title))
                .child(panel)
                .child(actions)
        })
    }

    fn transfer_peers(&self, id: i64, width: Pixels, palette: Palette, cx: &Context<Self>) -> Div {
        let peers = match &self.live_details {
            Some(LiveDetails::Peers(peer_id, result)) if *peer_id == id => match result {
                Ok(peers) if peers.is_empty() => return quiet("No peers connected.", palette),
                Ok(peers) => peers,
                Err(_) => return quiet("Couldn’t read connected peers. Retrying…", palette),
            },
            _ => return quiet("Loading peers…", palette),
        };
        let columns = width >= px(420.);
        let rates = |download: String, upload: String| {
            div()
                .flex()
                .justify_between()
                .gap_2()
                .font_family(MONO_FONT)
                .text_size(px(11.))
                .child(
                    div()
                        .text_right()
                        .when(columns, |el| el.w(px(57.)))
                        .child(download),
                )
                .child(
                    div()
                        .text_right()
                        .when(columns, |el| el.w(px(57.)))
                        .child(upload),
                )
        };
        let cell = |text: String, fixed: bool| {
            div()
                .min_w_0()
                .when(fixed, |el| el.w(px(54.)).flex_none())
                .when(!fixed, |el| el.flex_1())
                .font_family(MONO_FONT)
                .text_size(px(10.))
                .truncate()
                .child(text)
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                quiet(
                    format!(
                        "{} connected · {} encrypted",
                        peers.len(),
                        peers
                            .iter()
                            .filter(|peer| matches!(peer.encryption.as_str(), "Encrypted" | "TLS"))
                            .count()
                    ),
                    palette,
                )
                .text_xs(),
            )
            .when(columns, |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .px_2()
                        .gap_2()
                        .text_color(palette.quiet)
                        .child(cell("ADDRESS".into(), false))
                        .child(cell("CLIENT".into(), false))
                        .child(cell("FLAGS".into(), true))
                        .child(cell("LINK".into(), false))
                        .child(rates("DOWN".into(), "UP".into())),
                )
            })
            .children(peers.iter().take(self.inspector_item_limit).map(|peer| {
                field_box(palette)
                    .rounded(px(12.))
                    .flex()
                    .px_2()
                    .py_1()
                    .when(columns, |el| {
                        el.items_center()
                            .gap_2()
                            .child(cell(peer.endpoint.clone(), false))
                            .child(cell(peer.client.clone(), false))
                            .child(cell(
                                format!(
                                    "{}{}",
                                    peer.transport,
                                    if peer.seed { " · S" } else { "" }
                                ),
                                true,
                            ))
                    })
                    .when(!columns, |el| el.flex_col().gap_1())
                    .when(!columns, |el| {
                        el.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .font_family(MONO_FONT)
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .child(peer.endpoint.clone()),
                                )
                                .child(
                                    quiet(
                                        [
                                            &peer.transport[..],
                                            if peer.seed { "Seed" } else { "Peer" },
                                            &peer.client,
                                        ]
                                        .into_iter()
                                        .filter(|value| !value.is_empty())
                                        .collect::<Vec<_>>()
                                        .join(" · "),
                                        palette,
                                    )
                                    .text_xs()
                                    .w_full()
                                    .min_w_0()
                                    .line_clamp(2),
                                ),
                        )
                    })
                    .child({
                        let link = if peer.progress_ppm >= 0 {
                            format!(
                                "{} · {:.0}%",
                                peer.encryption,
                                f64::from(peer.progress_ppm) / 10_000.
                            )
                        } else {
                            peer.encryption.clone()
                        };
                        if columns {
                            cell(link, false)
                        } else {
                            quiet(link, palette).text_xs()
                        }
                    })
                    .child(rates(
                        if columns {
                            rate(peer.download_rate.into())
                        } else {
                            format!("↓ {}", rate(peer.download_rate.into()))
                        },
                        if columns {
                            rate(peer.upload_rate.into())
                        } else {
                            format!("↑ {}", rate(peer.upload_rate.into()))
                        },
                    ))
            }))
            .when(peers.len() > self.inspector_item_limit, |el| {
                el.child(
                    button("more-transfer-peers", "Show more peers", palette, false).on_click(
                        cx.listener(|view, _, _, cx| {
                            view.inspector_item_limit += FILE_PAGE_SIZE;
                            cx.notify();
                        }),
                    ),
                )
            })
    }

    fn transfer_trackers(
        &self,
        row: &Transfer,
        paused: bool,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Div {
        let id = row.id;
        let (trackers, dht) = match &self.live_details {
            Some(LiveDetails::Trackers(transfer_id, result, dht)) if *transfer_id == id => {
                match result {
                    Ok(trackers) => (trackers, dht.as_deref()),
                    Err(error) => return quiet(error.clone(), palette),
                }
            }
            _ => return quiet("Loading trackers…", palette),
        };
        let actions = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .mt_2()
            .child(
                button("add-tracker", "Add Tracker…", palette, false).on_click(
                    cx.listener(move |view, _, window, cx| view.edit_tracker(id, None, window, cx)),
                ),
            )
            .when(!paused && !trackers.is_empty(), |el| {
                el.child(
                    button(("reannounce", id as usize), "Reannounce", palette, false).on_click(
                        cx.listener(move |view, _, _, cx| {
                            view.send(Command::Reannounce(id), cx);
                        }),
                    ),
                )
            });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .when_some(crate::stall_reason(row, trackers), |el, reason| {
                el.child(
                    div()
                        .rounded(px(14.))
                        .bg(palette.tile_colors[0].0)
                        .p_3()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .child("Why it’s stalled"),
                        )
                        .child(quiet(reason, palette)),
                )
            })
            .child(
                quiet(
                    if trackers.is_empty() {
                        "No trackers configured".into()
                    } else {
                        format!("{} configured", trackers.len())
                    },
                    palette,
                )
                .text_xs(),
            )
            .when_some(dht, |el, status| {
                el.child(field_box(palette).rounded(px(12.)).child(detail(
                    "DHT",
                    status.to_owned(),
                    palette,
                )))
            })
            .when(!trackers.is_empty(), |el| {
                el.child(
                    field_box(palette).rounded(px(14.)).p_1().children(
                        trackers
                            .iter()
                            .take(self.inspector_item_limit)
                            .enumerate()
                            .map(|(i, tracker)| {
                                div()
                                    .px_2()
                                    .py_2()
                                    .when(i > 0, |el| el.border_t_1().border_color(palette.line))
                                    .min_w_0()
                                    .child(
                                        div()
                                            .id(("tracker-url", i))
                                            .w_full()
                                            .font_family(MONO_FONT)
                                            .text_xs()
                                            .font_weight(FontWeight::BOLD)
                                            .line_clamp(2)
                                            .tooltip(make_tooltip(tracker.url.clone(), palette))
                                            .child(tracker.url.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .items_center()
                                            .gap_2()
                                            .child(quiet(format!("Tier {}", tracker.tier), palette))
                                            .child(
                                                div()
                                                    .rounded_full()
                                                    .px_2()
                                                    .bg(palette.rail)
                                                    .text_xs()
                                                    .text_color(if tracker.error.is_empty() {
                                                        palette.quiet
                                                    } else {
                                                        palette.danger
                                                    })
                                                    .child(tracker.status.clone()),
                                            ),
                                    )
                                    .when(tracker.next_announce_secs >= 0, |el| {
                                        el.child(
                                            quiet(
                                                format!(
                                                    "Next announce in {}",
                                                    eta_time(tracker.next_announce_secs as u64)
                                                ),
                                                palette,
                                            )
                                            .text_xs(),
                                        )
                                    })
                                    .when(!tracker.error.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .text_xs()
                                                .text_color(palette.danger)
                                                .line_clamp(2)
                                                .child(tracker.error.clone()),
                                        )
                                    })
                                    .child(self.tracker_actions(id, i, tracker, palette, cx))
                            }),
                    ),
                )
            })
            .when(trackers.len() > self.inspector_item_limit, |el| {
                el.child(
                    button("more-trackers", "Show more trackers", palette, false).on_click(
                        cx.listener(|view, _, _, cx| {
                            view.inspector_item_limit += FILE_PAGE_SIZE;
                            cx.notify();
                        }),
                    ),
                )
            })
            .child(actions)
    }

    fn transfer_files(&self, id: i64, palette: Palette, cx: &Context<Self>) -> Div {
        let files = match &self.inspected_files {
            Some(Ok(files)) => files,
            Some(Err(error)) => return quiet(error.clone(), palette),
            None => return quiet("Waiting for torrent metadata…", palette),
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .children(files.iter().take(self.inspector_item_limit).map(|file| {
                let index = file.index;
                let priorities = [(0, "Skip"), (1, "Low"), (4, "Normal"), (7, "High")];
                let priority = priorities
                    .iter()
                    .find(|(value, _)| *value == file.priority)
                    .map_or_else(
                        || file.priority.to_string(),
                        |(_, label)| (*label).to_string(),
                    );
                let open = self.file_priority_open == Some((id, index));
                field_box(palette)
                    .rounded(px(12.))
                    .py_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().text_xs().line_clamp(2).child(file.path.clone()))
                                    .child(
                                        quiet(quantity(file.size), palette).font_family(MONO_FONT),
                                    ),
                            )
                            .child(
                                button(
                                    ("file-priority", index as usize),
                                    icon_label("alt-arrow-down", priority, palette.quiet),
                                    palette,
                                    false,
                                )
                                .flex_none()
                                .px_2()
                                .py_1()
                                .on_click(cx.listener(
                                    move |view, _, _, cx| {
                                        view.file_priority_open =
                                            if open { None } else { Some((id, index)) };
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .when(open, |el| {
                        el.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_1()
                                .pt_1()
                                .children(priorities.map(|(priority, label)| {
                                    choice(
                                        (label, index as usize),
                                        label,
                                        file.priority == priority,
                                        palette,
                                    )
                                    .px_2()
                                    .on_click(cx.listener(
                                        move |view, _, window, cx| {
                                            view.file_priority_open = None;
                                            view.send(
                                                Command::FilePriority(id, index, priority),
                                                cx,
                                            );
                                            window.focus(&view.rows_focus);
                                        },
                                    ))
                                })),
                        )
                    })
            }))
            .when(files.len() > self.inspector_item_limit, |el| {
                el.child(
                    button("more-transfer-files", "Show more files", palette, false).on_click(
                        cx.listener(|view, _, _, cx| {
                            view.inspector_item_limit += FILE_PAGE_SIZE;
                            cx.notify();
                        }),
                    ),
                )
            })
    }

    fn footer(
        &self,
        rows: &[&Transfer],
        width: Pixels,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Div {
        let rates = [
            ("arrow-down", "Download", palette.download),
            ("arrow-up", "Upload", palette.seed),
        ]
        .into_iter()
        .zip(traffic_rates(&self.transfers));
        let visible = rows.len();
        let mut count = if visible == self.transfers.len() {
            format!(
                "{visible} {}",
                if visible == 1 {
                    "transfer"
                } else {
                    "transfers"
                }
            )
        } else {
            format!("{visible} of {} transfers", self.transfers.len())
        };
        if self.selecting {
            let selected = rows
                .iter()
                .filter(|row| self.bulk_selection.contains(&row.id))
                .count();
            count.push_str(&format!(" · {selected} selected"));
        }
        let toggle = control("traffic-toggle", palette)
            .rounded_none()
            .flex_wrap()
            .justify_between()
            .gap_x_3()
            .gap_y_1()
            .min_h(px(36.))
            .px_3()
            .py(px(7.))
            .bg(if self.traffic_open {
                palette.rail
            } else {
                palette.paper
            })
            .text_color(palette.quiet)
            .text_size(px(11.))
            .child(div().font_family(MONO_FONT).child(count))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .when(self.traffic_open, |el| {
                        el.child(
                            quiet("LAST 60 SECONDS · WHOLE LIBRARY", palette)
                                .font_family(MONO_FONT)
                                .text_size(px(10.)),
                        )
                    })
                    .when(!self.traffic_open && width >= px(640.), |el| {
                        el.child(
                            div().relative().w(px(120.)).h(px(19.)).children(
                                self.traffic_history
                                    .iter()
                                    .zip([palette.download, palette.seed])
                                    .map(|(history, color)| {
                                        div().absolute().inset_0().child(
                                            rate_plot(
                                                history.iter().copied().collect(),
                                                color,
                                                palette,
                                            )
                                            .h(px(19.))
                                            .border_b_0(),
                                        )
                                    }),
                            ),
                        )
                    })
                    .when(!self.traffic_open, |el| {
                        el.children(rates.clone().map(|((arrow, _, color), bytes)| {
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(icon(arrow, color, 13.))
                                .child(
                                    div()
                                        .font_family(MONO_FONT)
                                        .text_color(color)
                                        .font_weight(FontWeight::BOLD)
                                        .child(rate(bytes)),
                                )
                        }))
                    })
                    .child(
                        icon("alt-arrow-down", palette.quiet, 13.).with_transformation(
                            gpui::Transformation::scale(size(
                                1.,
                                if self.traffic_open { 1. } else { -1. },
                            )),
                        ),
                    ),
            )
            .when(palette.interactive, |el| {
                el.tooltip(make_tooltip("Transfer activity", palette))
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.traffic_open = !view.traffic_open;
                        cx.notify();
                    }))
            });
        div()
            .flex_none()
            .child(toggle)
            .when(self.traffic_open, |el| {
                el.child(
                    div()
                        .bg(palette.rail)
                        .px_3()
                        .py_2()
                        .child(
                            div()
                                .flex()
                                .gap_4()
                                .children(rates.zip(&self.traffic_history).map(
                                    |(((arrow, label, color), current), history)| {
                                        let peak = history.iter().copied().fold(current, i64::max);
                                        div()
                                            .flex()
                                            .gap_3()
                                            .items_end()
                                            .when(width < px(640.), |el| el.flex_col().gap_1())
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .flex_none()
                                                    .gap_1()
                                                    .justify_between()
                                                    .gap_x_2()
                                                    .child(
                                                        icon_label(arrow, label, color).text_xs(),
                                                    )
                                                    .child(
                                                        div()
                                                            .font_family(MONO_FONT)
                                                            .text_size(px(if width >= px(640.) {
                                                                22.
                                                            } else {
                                                                15.
                                                            }))
                                                            .font_weight(FontWeight::BOLD)
                                                            .child(rate(current)),
                                                    )
                                                    .child(
                                                        quiet(
                                                            format!("Peak {}", rate(peak)),
                                                            palette,
                                                        )
                                                        .font_family(MONO_FONT)
                                                        .text_xs(),
                                                    ),
                                            )
                                            .child(div().flex_1().min_w_0().child(traffic_plot(
                                                history.clone(),
                                                color,
                                                palette,
                                            )))
                                    },
                                )),
                        )
                        .map(|chart| reveal(chart, "traffic-in", palette.motion)),
                )
            })
    }

    fn add_dialog(
        &self,
        draft: &Draft,
        palette: Palette,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let busy = draft.submitting;
        let controls = Palette {
            interactive: !busy,
            ..palette
        };
        let modes = div()
            .flex()
            .gap(px(3.))
            .p(px(3.))
            .rounded_full()
            .bg(palette.field)
            .children(
                [
                    (AddMode::Magnet, "Magnet link", "magnet"),
                    (AddMode::File, "Torrent file", "folder-open"),
                ]
                .into_iter()
                .enumerate()
                .map(|(i, (mode, label, symbol))| {
                    let active = mode == draft.mode;
                    let ink = if active { palette.paper } else { palette.quiet };
                    control(("add-mode", i), tab_palette(controls, active))
                        .px(px(10.))
                        .py_1()
                        .gap_1()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ink)
                        .when(active, |el| el.bg(palette.ink))
                        .child(icon(symbol, ink, 13.))
                        .child(label)
                        .on_click(
                            cx.listener(move |view, _, window, cx| view.set_mode(mode, window, cx)),
                        )
                }),
            );
        let source = if draft.mode == AddMode::Magnet {
            div()
                .flex()
                .flex_col()
                .gap(px(14.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .child("Magnet link"),
                        )
                        .child(self.input("magnet-frame", &self.magnet, palette, busy, window, cx)),
                )
                .when(draft.files.is_empty(), |el| {
                    el.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .child("When to start"),
                            )
                            .child(
                                div().flex().flex_wrap().gap_x_3().gap_y_1().children(
                                    [(false, "Review files first"), (true, "Start immediately")]
                                        .into_iter()
                                        .enumerate()
                                        .map(|(i, (immediate, label))| {
                                            let active = immediate == draft.start_immediately;
                                            control(("magnet-timing", i), controls)
                                                .gap(px(7.))
                                                .text_xs()
                                                .py_0p5()
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .size(px(15.))
                                                        .rounded_full()
                                                        .bg(if active {
                                                            palette.accent
                                                        } else {
                                                            palette.unticked()
                                                        })
                                                        .when(active, |el| {
                                                            el.child(
                                                                div()
                                                                    .size(px(7.))
                                                                    .rounded_full()
                                                                    .bg(palette.on_accent),
                                                            )
                                                        }),
                                                )
                                                .child(label)
                                                .on_click(cx.listener(move |view, _, _, cx| {
                                                    if let Some(draft) = &mut view.draft
                                                        && !draft.submitting
                                                        && draft.start_immediately != immediate
                                                    {
                                                        draft.start_immediately = immediate;
                                                        view.reset_preview();
                                                        cx.notify();
                                                    }
                                                }))
                                        }),
                                ),
                            ),
                    )
                })
        } else {
            let has_file = draft.file.is_some();
            let filename = draft
                .file
                .as_ref()
                .map(|path| {
                    path.file_name()
                        .unwrap_or(path.as_os_str())
                        .to_string_lossy()
                        .into_owned()
                })
                .unwrap_or_else(|| "Drop a .torrent file here".into());
            let detail = if draft.previewing {
                "Reading torrent…".into()
            } else if draft.files.len() == 1 {
                "1 file ready to review".into()
            } else if !draft.files.is_empty() {
                format!("{} files ready to review", draft.files.len())
            } else if has_file {
                "Drop another torrent to replace this file".into()
            } else {
                "The file list opens for review.".into()
            };
            let drop_zone = div()
                .id("drop-zone")
                .flex()
                .items_center()
                .gap(px(9.))
                .px_4()
                .py_2()
                .rounded(px(CARD_RADIUS))
                .bg(palette.field)
                .when(!has_file, |el| el.flex_col().py(px(15.)).text_center())
                .when(!busy, |el| el.on_drop(cx.listener(Self::dropped)))
                .drag_over::<ExternalPaths>(move |style, paths, _, _| {
                    if !busy && paths.paths().iter().any(|path| is_torrent(path)) {
                        style.bg(palette.select)
                    } else {
                        style
                    }
                })
                .when(!has_file, |el| {
                    el.child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(32.))
                            .rounded_full()
                            .bg(palette.select)
                            .text_color(palette.accent_ink)
                            .child(icon("arrow-down", palette.accent_ink, 17.)),
                    )
                })
                .child(
                    div()
                        .when(has_file, |el| el.flex_1())
                        .when(!has_file, |el| el.w_full())
                        .min_w_0()
                        .child(
                            div()
                                .text_sm()
                                .when(has_file, |el| el.truncate())
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(filename),
                        )
                        .child(quiet(detail, palette)),
                )
                .child(
                    button(
                        "pick-torrent",
                        if has_file {
                            "Replace…"
                        } else {
                            "Browse Files…"
                        },
                        controls,
                        false,
                    )
                    .flex_none()
                    .py_1p5()
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.pick_path(Picker::Torrent, window, cx)
                    })),
                );
            div().child(drop_zone)
        };
        let picked_bytes = draft
            .files
            .iter()
            .filter(|file| !draft.skipped.contains(&file.index))
            .fold(0_i64, |total, file| total.saturating_add(file.size));
        let selected_files = draft.files.len() - draft.skipped.len();
        let submit_label: String = if busy {
            "Adding…".into()
        } else if selected_files > 0 {
            format!(
                "Add {selected_files} {}",
                if selected_files == 1 { "file" } else { "files" }
            )
        } else if draft.mode == AddMode::Magnet
            && !draft.start_immediately
            && draft.files.is_empty()
        {
            if draft.previewing {
                "Fetching metadata…".into()
            } else {
                "Get File List".into()
            }
        } else if draft.mode == AddMode::Magnet && draft.start_immediately && !draft.start_paused {
            "Start Download".into()
        } else {
            "Add Torrent".into()
        };
        let can_submit = !busy
            && !draft.previewing
            && (draft.files.is_empty() || draft.skipped.len() < draft.files.len());
        let inset = px(if window.viewport_size().width < px(534.) {
            16.
        } else {
            23.
        });
        let reviewing = !draft.files.is_empty();
        let invalid_destination = draft.error.is_some() && self.entered_destination(cx).is_none();
        let side_by_side = reviewing && window.viewport_size().width >= px(780.);
        let destination = div()
            .id("add-destination")
            .track_focus(&self.add_destination_focus)
            .flex()
            .flex_col()
            .gap_3()
            .min_w_0()
            .when(side_by_side, |el| el.w(px(300.)).flex_none())
            .when_some(
                draft
                    .reviewed
                    .and_then(|index| draft.files.iter().find(|file| file.index == index)),
                |el, file| el.child(self.review_destination(file, palette, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Destination folder"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                self.input(
                                    "destination-frame",
                                    &self.destination,
                                    palette,
                                    busy,
                                    window,
                                    cx,
                                )
                                .flex_1()
                                .min_w_0()
                                .when(invalid_destination, |el| el.bg(palette.tile_colors[0].0)),
                            )
                            .child(
                                button("pick-folder", "Browse…", controls, false)
                                    .flex_none()
                                    .py_1p5()
                                    .on_click(cx.listener(|view, _, window, cx| {
                                        view.pick_path(Picker::Destination, window, cx)
                                    })),
                            ),
                    ),
            )
            .when_some(draft.space.result.as_ref(), |el, space| {
                let selected = if reviewing { format!("{} selected", quantity(picked_bytes)) } else { "Download size unknown".into() };
                let (available, insufficient) = match space {
                    Ok(bytes) => (
                        quantity(i64::try_from(*bytes).unwrap_or(i64::MAX)),
                        reviewing && (picked_bytes.max(0) as u64) > *bytes,
                    ),
                    Err(_) => ("Unavailable".into(), false),
                };
                el.child(
                    field_box(palette).flex().flex_col().gap_1()
                        .child(quiet(format!("{selected} · {available} available"), palette))
                        .when(insufficient, |el| el.child(
                            quiet("This selection may exceed the available space. Existing files can reduce what’s needed.", palette)
                                .text_color(palette.danger),
                        )),
                )
            })
            .when_some(draft.error.as_ref(), |el, error| {
                el.child(
                    field_box(palette)
                        .bg(Rgba {
                            a: 0.14,
                            ..palette.danger
                        })
                        .text_sm()
                        .text_color(palette.danger)
                        .child(error.clone()),
                )
            })
            .child(
                settings::settings_switch(
                    "start-paused",
                    "Start paused",
                    draft.start_paused,
                    controls,
                )
                .bg(palette.rail)
                .text_xs()
                .on_click(cx.listener(|view, _, _, cx| {
                    if let Some(draft) = &mut view.draft
                        && !draft.submitting
                    {
                        draft.start_paused = !draft.start_paused;
                        cx.notify();
                    }
                })),
            );
        let body = div()
            .id("add-form")
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.add_scroll)
            .flex()
            .flex_col()
            .gap_4()
            .px(inset)
            .pb_4()
            .child(
                div()
                    .id("add-source")
                    .track_focus(&self.add_source_focus)
                    .child(source),
            )
            .when(draft.previewing && draft.mode == AddMode::Magnet, |el| {
                el.child(
                    div()
                        .rounded(px(14.))
                        .bg(palette.rail)
                        .p_3()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(motion::pending(
                                    palette.blue,
                                    palette.motion && window.is_window_active(),
                                ))
                                .child(div().text_color(palette.blue).text_sm().child(format!(
                                    "Getting the file list… {}s elapsed",
                                    draft.preview_started.elapsed().as_secs()
                                ))),
                        )
                        .child(quiet(
                            "Only metadata is fetched. Files are downloaded after you confirm.",
                            palette,
                        )),
                )
            })
            .child(
                div()
                    .flex()
                    .gap_4()
                    .when(side_by_side, |el| el.items_start())
                    .when(!side_by_side, |el| el.flex_col())
                    .when(reviewing, |el| {
                        el.child(reveal(
                            self.review_files(draft, controls, window, cx)
                                .id("add-review")
                                .track_focus(&self.add_review_focus),
                            "file-review-in",
                            palette.motion,
                        ))
                    })
                    .child(destination),
            );

        div()
            .id("add-overlay")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .on_drop(cx.listener(Self::dropped))
            .p_3()
            .child(motion::backdrop(palette.motion))
            .child(
                div()
                    .id("add-dialog")
                    .flex()
                    .flex_col()
                    .w(px(if reviewing { 900. } else { 700. }))
                    .max_w_full()
                    .max_h_full()
                    .rounded(px(CARD_RADIUS))
                    .bg(palette.paper)
                    .shadow_lg()
                    .overflow_hidden()
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .px(inset)
                            .pt(inset)
                            .pb(px(17.))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_2()
                                    .min_w_0()
                                    .child(self.heading("Add Torrent", 23.))
                                    .child(modes),
                            )
                            .child(
                                nav_icon("close-add", "close", "Close Add Torrent", controls)
                                    .size(px(30.))
                                    .p_0()
                                    .on_click(cx.listener(|view, _, window, cx| {
                                        if view
                                            .draft
                                            .as_ref()
                                            .is_some_and(|draft| !draft.submitting)
                                        {
                                            view.close_add(window, cx);
                                        }
                                    })),
                            ),
                    )
                    .child(body)
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .px(inset)
                            .py_3()
                            .bg(palette.rail)
                            .rounded_bl(px(CARD_RADIUS))
                            .rounded_br(px(CARD_RADIUS))
                            .child(div().flex_1().when(reviewing, |el| {
                                el.child(
                                    quiet(
                                        format!(
                                            "{} of {} files · {}",
                                            draft.files.len() - draft.skipped.len(),
                                            draft.files.len(),
                                            quantity(picked_bytes)
                                        ),
                                        palette,
                                    )
                                    .font_family(MONO_FONT),
                                )
                            }))
                            .child(quiet_button("cancel-add", "Cancel", controls).on_click(
                                cx.listener(|view, _, window, cx| {
                                    if view.draft.as_ref().is_some_and(|draft| !draft.submitting) {
                                        view.close_add(window, cx);
                                    }
                                }),
                            ))
                            .when(
                                !reviewing
                                    && !busy
                                    && draft.mode == AddMode::Magnet
                                    && !draft.start_immediately
                                    && !draft.previewing
                                    && self.magnet.read(cx).text.trim().starts_with("magnet:?"),
                                |el| {
                                    el.child(
                                        quiet_button(
                                            "add-start-immediately",
                                            "Start immediately",
                                            controls,
                                        )
                                        .on_click(
                                            cx.listener(|view, _, _, cx| {
                                                view.reset_preview();
                                                if let Some(draft) = &mut view.draft {
                                                    draft.start_immediately = true;
                                                }
                                                view.submit(cx);
                                            }),
                                        ),
                                    )
                                },
                            )
                            .child(
                                button(
                                    "submit-add",
                                    submit_label,
                                    Palette {
                                        interactive: can_submit,
                                        ..palette
                                    },
                                    true,
                                )
                                .when(!can_submit, |el| el.opacity(0.55))
                                .on_click(cx.listener(|view, _, _, cx| view.submit(cx))),
                            ),
                    )
                    .map(|dialog| motion::reveal_dialog(dialog, "add-in", palette.motion)),
            )
    }

    fn review_files(
        &self,
        draft: &Draft,
        palette: Palette,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let search = self.file_search.read(cx).text.trim().to_lowercase();
        let entries = review_tree(
            &draft.files,
            &draft.collapsed_folders,
            &search,
            draft.file_limit + 1,
        );
        let has_more = entries.len() > draft.file_limit;

        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Files to download"),
                    )
                    .child(
                        quiet(
                            format!(
                                "{} of {} selected",
                                draft.files.len() - draft.skipped.len(),
                                draft.files.len()
                            ),
                            palette,
                        )
                        .font_family(MONO_FONT),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .when(draft.files.len() > 12, |el| {
                        el.child(
                            self.input(
                                "file-search-frame",
                                &self.file_search,
                                palette,
                                draft.submitting,
                                window,
                                cx,
                            )
                            .min_w(px(128.))
                            .flex_1(),
                        )
                    })
                    .child(
                        button("select-all-files", "Select all", palette, false)
                            .py_1()
                            .on_click(cx.listener(|view, _, _, cx| {
                                if let Some(draft) = &mut view.draft
                                    && !draft.submitting
                                {
                                    draft.skipped.clear();
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        button("clear-files", "Clear", palette, false)
                            .py_1()
                            .on_click(cx.listener(|view, _, _, cx| {
                                if let Some(draft) = &mut view.draft
                                    && !draft.submitting
                                {
                                    draft.skipped =
                                        draft.files.iter().map(|file| file.index).collect();
                                    cx.notify();
                                }
                            })),
                    ),
            )
            .child(
                div()
                    .id("review-list")
                    .max_h((window.viewport_size().height * 0.42).min(px(310.)))
                    .overflow_y_scroll()
                    .track_scroll(&self.file_scroll)
                    .rounded(px(12.))
                    .bg(palette.rail)
                    .when(entries.is_empty(), |el| {
                        el.child(quiet("No matching files.", palette).p_2())
                    })
                    .children(
                        entries
                            .into_iter()
                            .take(draft.file_limit)
                            .map(|entry| match entry {
                                ReviewEntry::Folder(path, depth) => self.review_folder(
                                    path,
                                    depth,
                                    draft,
                                    search.is_empty(),
                                    palette,
                                    cx,
                                ),
                                ReviewEntry::File(file, depth) => {
                                    self.review_row(file, depth, draft, palette, cx)
                                }
                            }),
                    )
                    .when(has_more, |el| {
                        el.child(
                            button("more-review-files", "Show more files", palette, false)
                                .m_1()
                                .on_click(cx.listener(|view, _, _, cx| {
                                    if let Some(draft) = &mut view.draft
                                        && !draft.submitting
                                    {
                                        draft.file_limit += FILE_PAGE_SIZE;
                                        cx.notify();
                                    }
                                })),
                        )
                    }),
            )
    }

    fn review_folder(
        &self,
        path: &Path,
        depth: usize,
        draft: &Draft,
        can_toggle: bool,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Div {
        let collapsed = can_toggle && draft.collapsed_folders.contains(path);
        let label = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        let path = path.to_owned();
        let interaction = Palette {
            interactive: palette.interactive && can_toggle && !draft.submitting,
            ..palette
        };
        div().pl(review_indent(depth)).child(
            control(
                gpui::SharedString::from(format!("review-folder:{}", path.display())),
                interaction,
            )
            .h(px(31.))
            .px_2()
            .gap_2()
            .font_weight(FontWeight::SEMIBOLD)
            .text_sm()
            .text_color(palette.quiet)
            .child(div().w(px(14.)).child(if collapsed { "▸" } else { "▾" }))
            .child(div().min_w_0().truncate().child(label))
            .when(interaction.interactive, |el| {
                el.tooltip(make_tooltip(path.display().to_string(), palette))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        if let Some(draft) = &mut view.draft
                            && !draft.submitting
                        {
                            if !draft.collapsed_folders.remove(&path) {
                                draft.collapsed_folders.insert(path.clone());
                            }
                            cx.notify();
                        }
                    }))
            }),
        )
    }

    fn review_destination(&self, file: &TorrentFile, palette: Palette, cx: &Context<Self>) -> Div {
        let preview = if let Some(folder) = self.entered_destination(cx) {
            let (name, subfolder) = file_parts(&file.path);
            let folder = folder.join(subfolder.unwrap_or_default());
            field_box(palette)
                .id("review-path")
                .tooltip(make_tooltip(
                    folder.join(name).display().to_string(),
                    palette,
                ))
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .child(folder.display().to_string()),
                )
                .child(
                    div()
                        .w_full()
                        .line_clamp(2)
                        .text_color(palette.accent_ink)
                        .child(name.to_owned()),
                )
        } else {
            field_box(palette)
                .id("review-path")
                .child("Choose a folder to see the full save path.")
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(quiet("WILL BE SAVED AS", palette).font_family(MONO_FONT))
            .child(preview.rounded(px(12.)).font_family(MONO_FONT).text_xs())
    }

    fn review_row(
        &self,
        file: &TorrentFile,
        depth: usize,
        draft: &Draft,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Div {
        let index = file.index;
        let selected = !draft.skipped.contains(&index);
        let (name, _) = file_parts(&file.path);
        div()
            .flex()
            .items_center()
            .gap_1()
            .pl(review_indent(depth))
            .pr_1()
            .py_1()
            .rounded(px(10.))
            .when(Some(index) == draft.reviewed, |el| el.bg(palette.hover))
            .child(
                control(("file-selection", index as usize), palette)
                    .flex_none()
                    .p_1()
                    .tooltip(make_tooltip(
                        format!("{} {}", if selected { "Skip" } else { "Download" }, name),
                        palette,
                    ))
                    .child(checkmark(selected, palette))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        if let Some(draft) = &mut view.draft
                            && !draft.submitting
                        {
                            if !draft.skipped.remove(&index) {
                                draft.skipped.insert(index);
                            }
                            draft.reviewed = Some(index);
                            cx.notify();
                        }
                    })),
            )
            .child(
                control(("file-preview", index as usize), palette)
                    .flex_col()
                    .items_start()
                    .flex_1()
                    .min_w_0()
                    .px_2()
                    .py_0p5()
                    .when(!selected, |el| el.text_color(palette.quiet))
                    .tooltip(make_tooltip(file.path.clone(), palette))
                    .child(
                        div()
                            .max_w_full()
                            .truncate()
                            .text_sm()
                            .line_height(px(17.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name.to_owned()),
                    )
                    .on_click(cx.listener(move |view, _, _, cx| {
                        if let Some(draft) = &mut view.draft
                            && !draft.submitting
                        {
                            draft.reviewed = Some(index);
                            cx.notify();
                        }
                    })),
            )
            .child(
                div()
                    .flex_none()
                    .text_right()
                    .pr_2()
                    .child(quiet(quantity(file.size), palette).font_family(MONO_FONT))
                    .child(
                        quiet(if selected { "Selected" } else { "Skipped" }, palette)
                            .when(selected, |el| el.text_color(palette.accent_ink)),
                    ),
            )
    }

    fn input(
        &self,
        id: impl Into<ElementId>,
        field: &Entity<TextField>,
        palette: Palette,
        read_only: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        field_box(palette)
            .id(id)
            .rounded_full()
            .when(
                palette.keyboard_focus && field.read(cx).focus.is_focused(window),
                |el| el.border_color(palette.focus_ring),
            )
            .when(!read_only, |el| el.child(field.clone()))
            .when(read_only, |el| {
                el.child(
                    div()
                        .line_height(px(22.))
                        .truncate()
                        .child(field.read(cx).text.clone()),
                )
            })
    }

    fn heading(&self, text: impl Into<gpui::SharedString>, em: f32) -> Div {
        div()
            .font(self.heading_font.clone())
            .font_weight(FontWeight::BOLD)
            .text_size(px(em))
            .line_height(px(em * 1.14))
            .child(text.into())
    }
}

impl Render for Desktop {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.prepare_settings_forms(window, cx);
        let palette = Palette {
            keyboard_focus: self.keyboard_focus,
            motion: !self.preferences.reduce_motion,
            ..Palette::new(
                window.appearance(),
                self.preferences.theme,
                self.preferences.accent,
            )
        };
        let library_palette = Palette {
            interactive: self.draft.is_none() && self.editor.is_none(),
            ..palette
        };
        let viewport = window.viewport_size();
        let width = viewport.width;
        let wide = width >= px(1280.);
        let narrow = width < px(732.);
        let below = width <= px(936.);
        let collapsed = self.preferences.collapsed;
        let wrapped = narrow && !collapsed;
        let scroll_workspace = wrapped && !self.settings;
        let inspected_rows = if self.settings {
            Vec::new()
        } else {
            let rows = self.visible_rows();
            let start = if rows.len() > VIRTUAL_ROW_THRESHOLD {
                self.virtual_list
                    .logical_scroll_top()
                    .item_ix
                    .saturating_sub(2)
            } else {
                0
            };
            // Include rows on both sides of the viewport to cover scrolling and resize.
            let count = (f32::from(viewport.height) / 28.).ceil() as usize + 12;
            rows.into_iter()
                .skip(start)
                .take(count.max(VIRTUAL_ROW_THRESHOLD))
                .map(|row| row.id)
                .collect()
        };
        if inspected_rows != self.inspected_rows {
            let _ = self
                .commands
                .send(Command::InspectRows(inspected_rows.clone()));
            self.inspected_rows = inspected_rows;
        }
        let rows = self.visible_rows();
        let row = self.inspected_row(&rows);
        let show_inspector = self.inspector_open
            && !self.settings
            && row.is_some()
            && (!narrow || !self.traffic_open);
        let inspector_in_library = show_inspector && below && narrow;
        let sidebar_width = if collapsed {
            px(if narrow { 53. } else { 65. })
        } else if wrapped {
            px(0.)
        } else {
            self.sidebar_width
                .unwrap_or(px(if wide { 240. } else { 178. }))
        };
        let inspector_width = if below || !show_inspector {
            px(0.)
        } else {
            let maximum = (width - sidebar_width - px(350.)).clamp(px(245.), px(500.));
            self.inspector_width
                .unwrap_or(px(if wide { 390. } else { 283. }))
                .min(maximum)
        };
        let inspector_extent = if below {
            self.inspector_height
                .unwrap_or_else(|| {
                    let preferred = px(if width >= px(534.) { 268. } else { 244. });
                    if narrow {
                        preferred.min(viewport.height * 0.38)
                    } else {
                        preferred
                    }
                })
                .min(viewport.height * 0.65)
        } else {
            inspector_width
        };
        let list_width = width - sidebar_width - inspector_width - px(2. * library_inset(width));
        let toolbar_width = list_width + inspector_width;
        let toolbar = || {
            div()
                .flex_none()
                .px(px(library_inset(width)))
                .pt(px(if wrapped { 10. } else { 13. }))
                .pb_2()
                .child(if self.selecting {
                    self.selection_toolbar(&rows, library_palette, cx)
                } else {
                    self.library_toolbar(library_palette, toolbar_width, wrapped, window, cx)
                })
        };
        let main = div()
            .id("main-content")
            .flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .when(wrapped, |el| el.w(width).flex_col())
            .when(scroll_workspace, |el| {
                el.overflow_y_scroll().track_scroll(&self.narrow_scroll)
            })
            .when(inspector_in_library, |el| el.flex_col())
            .child(self.library(
                &rows,
                library_palette,
                list_width,
                scroll_workspace,
                window,
                cx,
            ))
            .when(show_inspector && (!below || inspector_in_library), |el| {
                el.child(self.inspector(row, library_palette, below, width, inspector_extent, cx))
            });
        let work_area = div()
            .flex()
            .min_h_0()
            .when(wrapped, |el| el.w(width).flex_col())
            .flex_1()
            .when(wrapped && !self.settings, |el| el.child(toolbar()))
            .when(!self.settings, |el| {
                el.child(reveal(
                    self.sidebar(library_palette, width, sidebar_width, wrapped, cx),
                    ("sidebar-in", usize::from(collapsed)),
                    palette.motion,
                ))
            })
            .when(self.settings && !narrow && !self.reviewing_import(), |el| {
                el.child(self.settings_sidebar(library_palette, window, cx))
            })
            .child(if self.settings {
                reveal(
                    self.settings(library_palette, window, cx),
                    "settings-in",
                    palette.motion,
                )
            } else {
                reveal(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .min_h_0()
                        .flex_1()
                        .when(!wrapped, |el| el.child(toolbar()))
                        .child(main),
                    "library-in",
                    palette.motion,
                )
            });
        let content = div()
            .id("workspace")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(work_area)
            .when(show_inspector && below && !inspector_in_library, |el| {
                el.child(self.inspector(row, library_palette, below, width, inspector_extent, cx))
            });
        div()
            .id("fero")
            .track_focus(&self.focus)
            .relative()
            .key_context(if self.draft.is_some() {
                "FeroAdd"
            } else if self.editor.is_some() {
                "FeroManagement"
            } else if self.settings {
                "FeroSettings"
            } else {
                "FeroLibrary"
            })
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .font(self.body_font.clone())
            .text_size(px(14.))
            .bg(palette.paper)
            .text_color(palette.ink)
            .capture_key_down(cx.listener(|view, _, _, cx| {
                view.set_keyboard_focus(true, cx);
            }))
            .capture_any_mouse_down(cx.listener(|view, _, _, cx| {
                view.set_keyboard_focus(false, cx);
            }))
            .on_mouse_move(cx.listener(|view, event: &gpui::MouseMoveEvent, _, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    view.resize_drag = None;
                } else if let Some((pane, size, start)) = view.resize_drag {
                    let delta = event.position - start;
                    let offset = match pane {
                        ResizablePane::Sidebar => delta.x,
                        ResizablePane::InspectorWidth => -delta.x,
                        ResizablePane::InspectorHeight => -delta.y,
                    };
                    view.set_pane_size(pane, size + offset, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, _, _, _| view.resize_drag = None),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|view, _, _, _| view.resize_drag = None),
            )
            .on_action(
                cx.listener(|view, _: &OpenAdd, window, cx| view.begin_add(None, window, cx)),
            )
            .on_action(cx.listener(|view, _: &OpenSettings, window, cx| {
                view.show_settings(!view.settings, window, cx);
            }))
            .on_action(cx.listener(|view, _: &ToggleSidebar, _, cx| view.toggle_sidebar(cx)))
            .on_action(cx.listener(|view, _: &PasteMagnet, window, cx| {
                if let Some(link) = cx.read_from_clipboard().and_then(|item| item.text())
                    && link.trim().starts_with("magnet:?")
                {
                    view.begin_add(Some(Source::Magnet(link.trim().to_owned())), window, cx);
                }
            }))
            .on_action(cx.listener(|view, _: &Find, window, cx| {
                view.set_keyboard_focus(true, cx);
                view.narrow_scroll.set_offset(gpui::Point::default());
                window.focus(&view.search.read(cx).focus);
                cx.notify();
            }))
            .on_action(cx.listener(|view, _: &Submit, _, cx| {
                if view.editor.is_some() {
                    view.save_editor(cx);
                } else {
                    view.submit(cx);
                }
            }))
            .on_action(cx.listener(|view, _: &Dismiss, window, cx| {
                if let Some(editor) = &view.editor {
                    if !editor.busy() {
                        view.close_editor(window, cx);
                    }
                } else if view.draft.as_ref().is_some_and(|draft| !draft.submitting) {
                    view.close_add(window, cx);
                } else if view.sort_open {
                    view.sort_open = false;
                    cx.notify();
                } else if view.file_priority_open.take().is_some() {
                    cx.notify();
                } else if view.draft.is_none() && view.settings {
                    view.back_from_settings(window, cx);
                } else if view.selecting {
                    view.selecting = false;
                    view.bulk_selection.clear();
                    window.focus(&view.rows_focus);
                    cx.notify();
                } else if view.draft.is_none() && view.traffic_open {
                    view.traffic_open = false;
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|view, _: &Tab, window, cx| {
                view.set_keyboard_focus(true, cx);
                window.focus_next();
                view.reveal_add_focus(window, cx);
            }))
            .on_action(cx.listener(|view, _: &BackTab, window, cx| {
                view.set_keyboard_focus(true, cx);
                window.focus_prev();
                view.reveal_add_focus(window, cx);
            }))
            .on_drop(cx.listener(Self::dropped))
            .child(content)
            .when_some(self.management.network_problem.as_ref(), |el, problem| {
                if self.settings {
                    return el;
                }
                let held = self.transfers.iter().filter(|row| row.state == "Waiting for network").count();
                el.child(reveal(
                    div()
                        .flex_none()
                        .mx_3()
                        .mb_1()
                        .rounded(px(14.))
                        .px_4()
                        .py_2()
                        .gap_2()
                        .bg(palette.tile_colors[0].0)
                        .text_color(palette.danger)
                        .text_sm()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .child(div().flex_1().min_w(px(160.))
                            .child(icon_label("danger-circle", if held == 0 { problem.clone() } else {
                                format!("{problem} · {held} held")
                            }, palette.danger))
                            .child(quiet("Fero won’t use a different route. Transfers you paused stay paused.", palette).text_xs()))
                        .child(
                                button(
                                    "route-settings",
                                    "Network settings…",
                                    library_palette,
                                    false,
                                )
                                .on_click(cx.listener(
                                    |view, _, window, cx| {
                                        view.open_settings_section(
                                            SettingsSection::Network,
                                            window,
                                            cx,
                                        );
                                    },
                                )),
                        ),
                    "network-notice-in",
                    palette.motion,
                ))
            })
            .when_some(self.error.as_ref(), |el, error| {
                el.child(reveal(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .px_4()
                        .py_2()
                        .bg(palette.select)
                        .text_color(palette.danger)
                        .text_sm()
                        .child(error.clone())
                        .child(
                            button("dismiss-error", "Dismiss", library_palette, false).on_click(
                                cx.listener(|view, _, _, cx| {
                                    view.error = None;
                                    cx.notify();
                                }),
                            ),
                        ),
                    "error-notice-in",
                    palette.motion,
                ))
            })
            .when(!self.settings, |el| {
                el.child(self.footer(&rows, width, library_palette, cx))
            })
            .when(!self.settings && library_palette.interactive, |el| {
                el.child(
                    div()
                        .id("library-drop-preview")
                        .absolute()
                        .inset_0()
                        .invisible()
                        .drag_over::<ExternalPaths>(move |style, paths, _, _| {
                            if paths.paths().iter().any(|path| is_torrent(path)) {
                                style.visible()
                            } else {
                                style
                            }
                        })
                        .flex()
                        .flex_col()
                        .gap_3()
                        .justify_center()
                        .items_center()
                        .bg(palette.select)
                        .child(
                            div()
                                .size(px(72.))
                                .rounded(px(20.))
                                .bg(palette.accent)
                                .flex()
                                .justify_center()
                                .items_center()
                                .child(icon("arrow-down", palette.on_accent, 31.)),
                        )
                        .child(self.heading("Drop to review", 26.))
                        .child(quiet("Nothing downloads until you confirm.", palette)),
                )
            })
            .when_some(self.draft.as_ref(), |el, draft| {
                el.child(self.add_dialog(draft, palette, window, cx))
            })
            .when_some(self.editor.as_ref(), |el, editor| {
                el.child(self.editor_dialog(editor, palette, window, cx))
            })
    }
}

fn tab_palette(palette: Palette, active: bool) -> Palette {
    if active {
        Palette {
            hover: palette.ink,
            focus_ring: palette.accent,
            ..palette
        }
    } else {
        palette
    }
}

fn control(id: impl Into<ElementId>, palette: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .rounded_full()
        .border_1()
        .border_color(gpui::transparent_black())
        .when(palette.interactive, |el| {
            el.tab_index(0)
                .cursor_pointer()
                .when(palette.keyboard_focus, |el| {
                    el.focus(move |el| el.border_color(palette.focus_ring))
                })
                .hover(move |el| el.bg(palette.hover))
                .active(move |el| {
                    el.bg(palette.hover.blend(Rgba {
                        a: 0.09,
                        ..palette.ink
                    }))
                })
        })
}

fn button(
    id: impl Into<ElementId>,
    label: impl IntoElement,
    palette: Palette,
    primary: bool,
) -> Stateful<Div> {
    let interaction = if primary {
        Palette {
            hover: palette.accent.blend(Rgba {
                a: 0.1,
                ..palette.on_accent
            }),
            ..palette
        }
    } else {
        palette
    };
    control(id, interaction)
        .whitespace_nowrap()
        .px(px(13.))
        .py_2()
        .justify_center()
        .text_xs()
        .line_height(px(17.))
        .font_weight(FontWeight::BOLD)
        .bg(if primary {
            palette.accent
        } else {
            palette.field
        })
        .when(primary, |el| el.text_color(palette.on_accent).shadow_sm())
        .when(
            primary && palette.interactive && palette.keyboard_focus,
            |el| {
                // An edge ring vanishes into the fill or the page, so leave a gap and ring outside it.
                el.focus(move |el| {
                    el.border_color(palette.on_accent)
                        .shadow(vec![gpui::BoxShadow {
                            color: palette.accent_ink.into(),
                            offset: gpui::point(px(0.), px(0.)),
                            // GPUI draws nothing at zero blur.
                            blur_radius: px(0.5),
                            spread_radius: px(2.),
                        }])
                })
            },
        )
        .child(label)
}

fn quiet_button(id: impl Into<ElementId>, label: &'static str, palette: Palette) -> Stateful<Div> {
    control(id, palette)
        .whitespace_nowrap()
        .px(px(7.))
        .py_2()
        .text_xs()
        .line_height(px(17.))
        .font_weight(FontWeight::BOLD)
        .text_color(palette.quiet)
        .child(label)
}

fn field_box(palette: Palette) -> Div {
    div()
        .px_3()
        .py_1p5()
        .rounded(px(18.))
        .bg(palette.field)
        // Invisible until a caller colours it as the focus ring.
        .border_1()
        .border_color(gpui::transparent_black())
}

fn heading_size(width: gpui::Pixels, minimum: f32) -> f32 {
    (f32::from(width) * 0.033 + 2.).clamp(minimum, 44.)
}

fn library_inset(width: Pixels) -> f32 {
    if width < px(732.) { 10. } else { 12. }
}

fn checkbox(
    id: impl Into<ElementId>,
    label: impl Into<gpui::SharedString>,
    checked: bool,
    palette: Palette,
) -> Stateful<Div> {
    control(id, palette)
        .gap_2()
        .px_2()
        .py_1()
        .text_sm()
        .child(checkmark(checked, palette))
        .child(div().flex_1().min_w_0().child(label.into()))
}

fn checkmark(checked: bool, palette: Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(17.))
        .rounded(px(6.))
        .when(!checked, |el| el.bg(palette.unticked()))
        .when(checked, |el| {
            el.bg(palette.accent)
                .text_color(palette.on_accent)
                .child(icon("check", palette.on_accent, 14.))
        })
}

fn choice(
    id: impl Into<ElementId>,
    label: &'static str,
    selected: bool,
    palette: Palette,
) -> Stateful<Div> {
    button(id, label, palette, false)
        .py_1p5()
        .when(selected, |el| el.bg(palette.select))
}

fn quiet(text: impl Into<gpui::SharedString>, palette: Palette) -> Div {
    div().text_xs().text_color(palette.quiet).child(text.into())
}

fn icon_label(name: &'static str, label: impl Into<gpui::SharedString>, color: Rgba) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(icon(name, color, 13.))
        .child(label.into())
}

struct Tooltip(gpui::SharedString, Palette);

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        field_box(self.1)
            // A tooltip is its own view, so it does not inherit the window's font.
            .font_family(BODY_FONT)
            .max_w(px(310.))
            .text_sm()
            .text_color(self.1.ink)
            .shadow_md()
            .child(self.0.clone())
    }
}

fn make_tooltip(
    label: impl Into<gpui::SharedString>,
    palette: Palette,
) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView + 'static {
    let label = label.into();
    move |_, cx| cx.new(|_| Tooltip(label.clone(), palette)).into()
}

fn nav_icon(
    id: impl Into<ElementId>,
    glyph: &'static str,
    label: &'static str,
    palette: Palette,
) -> Stateful<Div> {
    control(id, palette)
        .min_w(px(32.))
        .h(px(32.))
        .justify_center()
        .child(icon(glyph, palette.quiet, 16.))
        .tooltip(make_tooltip(label, palette))
}

fn settings_row(label: &'static str) -> Div {
    div().flex().flex_col().gap_2().pt_3().child(
        div()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .child(label),
    )
}

fn file_parts(path: &str) -> (&str, Option<&str>) {
    let file = Path::new(path);
    let name = file
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path);
    let parent = file
        .parent()
        .and_then(Path::to_str)
        .filter(|path| !path.is_empty());
    (name, parent)
}

enum ReviewEntry<'a> {
    Folder(&'a Path, usize),
    File(&'a TorrentFile, usize),
}

fn review_indent(depth: usize) -> Pixels {
    px(4. + 14. * depth.min(6) as f32)
}

fn review_tree<'a>(
    files: &'a [TorrentFile],
    collapsed: &HashSet<PathBuf>,
    query: &str,
    limit: usize,
) -> Vec<ReviewEntry<'a>> {
    let mut entries = Vec::new();
    let mut shown_folders = HashSet::new();
    'files: for file in files {
        if !query.is_empty() && !file.path.to_lowercase().contains(query) {
            continue;
        }
        let folders: Vec<_> = Path::new(&file.path)
            .ancestors()
            .skip(1)
            .filter(|parent| parent.file_name().is_some())
            .collect();
        for (depth, folder) in folders.iter().rev().copied().enumerate() {
            if shown_folders.insert(folder) {
                entries.push(ReviewEntry::Folder(folder, depth));
                if entries.len() == limit {
                    break 'files;
                }
            }
            if query.is_empty() && collapsed.contains(folder) {
                continue 'files;
            }
        }
        entries.push(ReviewEntry::File(file, folders.len()));
        if entries.len() == limit {
            break;
        }
    }
    entries
}

fn absolute_folder(text: &str) -> Option<PathBuf> {
    let path = match text.strip_prefix("~/") {
        Some(relative) => dirs::home_dir()?.join(relative),
        None => PathBuf::from(text),
    };
    path.is_absolute().then_some(path)
}

fn detail(label: &'static str, value: String, palette: Palette) -> Div {
    div()
        .flex()
        .items_baseline()
        .min_w_0()
        .gap_2()
        .text_sm()
        .child(div().flex_none().text_color(palette.quiet).child(label))
        .child(
            div()
                .id(label)
                .flex_1()
                .min_w_0()
                .truncate()
                .text_right()
                .font_family(MONO_FONT)
                .tooltip(make_tooltip(value.clone(), palette))
                .child(value),
        )
}

fn progress(row: &Transfer, height: f32, palette: Palette, segmented: bool) -> ProgressTrack {
    ProgressTrack {
        id: row.id,
        height: px(height),
        value: row.progress,
        track: palette.track,
        animate: palette.motion,
        pieces: if segmented {
            row.row_pieces.clone()
        } else {
            Vec::new()
        },
        fill: match row.state.as_str() {
            "Seeding" => palette.seed,
            "Downloading" => palette.download,
            "Waiting for peers" => palette.amber,
            "Error" => palette.danger,
            _ => palette.quiet,
        },
    }
}

fn download_pieces(map: &PieceMap, panel_width: gpui::Pixels, palette: Palette) -> Div {
    let colors = [
        palette.track,
        palette.track.blend(Rgba {
            a: 0.47,
            ..palette.download
        }),
        palette.download,
    ];
    let cells = map.cells.clone();
    let columns = (f32::from(panel_width) / 7.).floor().max(1.) as usize;
    let grid_height = cells.len().div_ceil(columns) as f32 * 8. - 2.;
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_baseline()
                .justify_between()
                .gap_x_2()
                .child(
                    quiet("PIECE MAP", palette)
                        .font_family(MONO_FONT)
                        .text_size(px(10.)),
                )
                .child(
                    quiet(format!("{} each", quantity(map.piece_size.into())), palette)
                        .font_family(MONO_FONT)
                        .text_size(px(10.)),
                ),
        )
        .child(
            div()
                .font_family(MONO_FONT)
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("{} of {} pieces", map.have, map.total)),
        )
        .child(
            div().rounded_sm().overflow_hidden().child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let clip = window.content_mask().bounds;
                        if !clip.intersects(&bounds) {
                            return;
                        }
                        let pitch = bounds.size.width / columns as f32;
                        for (index, state) in cells.into_iter().enumerate() {
                            let x = bounds.left() + pitch * (index % columns) as f32;
                            let y = bounds.top() + px((index / columns) as f32 * 8.);
                            let cell_bounds =
                                Bounds::new(point(x, y), size(pitch - px(2.), px(6.)));
                            if clip.intersects(&cell_bounds) {
                                let mut cell = fill(cell_bounds, colors[state as usize]);
                                cell.corner_radii = px(1.).into();
                                window.paint_quad(cell);
                            }
                        }
                    },
                )
                .w_full()
                .h(px(grid_height)),
            ),
        )
        .child(
            div().flex().flex_wrap().gap_x(px(10.)).children(
                [
                    ("Have", colors[2]),
                    ("Some", colors[1]),
                    ("Missing", colors[0]),
                ]
                .into_iter()
                .map(|(label, color)| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(div().size(px(7.)).rounded(px(2.)).bg(color))
                        .child(quiet(label, palette).text_size(px(11.)))
                }),
            ),
        )
        .when(map.total as usize > map.cells.len(), |el| {
            el.child(quiet("Cells show groups of pieces", palette).text_xs())
        })
}

fn download_samples(history: &VecDeque<(Instant, i32)>, now: Instant) -> [i64; RATE_SAMPLES] {
    let mut samples = [0; RATE_SAMPLES];
    for &(at, bytes) in history {
        let age = now.saturating_duration_since(at);
        if age <= RATE_WINDOW {
            let index = RATE_SAMPLES - 1 - (age.as_secs() / RATE_INTERVAL.as_secs()) as usize;
            samples[index] = samples[index].max(i64::from(bytes));
        }
    }
    samples
}

fn download_chart(history: &VecDeque<(Instant, i32)>, palette: Palette) -> Div {
    let samples = download_samples(history, Instant::now());
    let peak = samples.into_iter().max().unwrap_or(0);
    div()
        .flex()
        .flex_col()
        .gap_2()
        .py_2()
        .border_t_1()
        .border_color(palette.line)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .font_family(MONO_FONT)
                .child(quiet("Last 60 s · Download", palette))
                .child(quiet(format!("Peak {}", rate(peak)), palette)),
        )
        .child(traffic_plot(
            samples.into_iter().collect(),
            palette.download,
            palette,
        ))
}

pub(crate) fn traffic_rates(transfers: &[Transfer]) -> [i64; 2] {
    transfers.iter().fold([0, 0], |[down, up], row| {
        [
            down + i64::from(row.download_rate),
            up + i64::from(row.upload_rate),
        ]
    })
}

fn traffic_plot(history: VecDeque<i64>, color: Rgba, palette: Palette) -> impl IntoElement {
    let peak = history.iter().copied().max().unwrap_or(0).max(1) as f32;
    let missing = RATE_SAMPLES - history.len();
    let bars = std::iter::repeat_n(0, missing).chain(history).map(|rate| {
        div()
            .flex_1()
            .rounded(px(2.))
            .bg(palette.field)
            .flex()
            .items_end()
            .child(
                div()
                    .w_full()
                    .rounded(px(2.))
                    .bg(color)
                    .h(relative(rate as f32 / peak)),
            )
    });
    div().flex().gap(px(3.)).h(px(46.)).my_1().children(bars)
}

fn rate_plot(rates: Vec<i64>, color: Rgba, palette: Palette) -> gpui::Canvas<()> {
    let peak = rates.iter().copied().max().unwrap_or(0).max(1) as f32;
    let first_sample = RATE_SAMPLES - rates.len();
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let mut line = PathBuilder::stroke(px(1.5));
            for (i, rate) in rates.into_iter().enumerate() {
                let x = bounds.left()
                    + px(2.)
                    + (bounds.size.width - px(4.))
                        * ((first_sample + i) as f32 / (RATE_SAMPLES - 1) as f32);
                let y =
                    bounds.bottom() - px(2.) - (bounds.size.height - px(4.)) * (rate as f32 / peak);
                if i == 0 {
                    // Keep the first sample visible before there is a line to draw.
                    line.move_to(point(x - px(1.), y));
                }
                line.line_to(point(x, y));
            }
            if let Ok(path) = line.build() {
                window.paint_path(path, color);
            }
        },
    )
    .w_full()
    .h(px(56.))
    .border_b_1()
    .border_color(palette.line)
}

fn swarm_availability(map: &PieceMap) -> String {
    if map.available_copies_milli < 0 {
        "Unavailable while seeding".into()
    } else {
        format!(
            "{:.2} distributed copies",
            map.available_copies_milli as f64 / 1000.
        )
    }
}

fn eta_time(seconds: u64) -> String {
    match seconds {
        0..=59 => format!("{seconds}s"),
        60..=3599 => format!("{}m {}s", seconds / 60, seconds % 60),
        _ => format!("{}h {}m", seconds / 3600, (seconds % 3600) / 60),
    }
}

fn state_color(state: &str, palette: Palette) -> Rgba {
    match state {
        "Seeding" => palette.seed,
        "Downloading" => palette.download,
        "Waiting for peers" => palette.amber,
        "Waiting for network" => palette.danger,
        "Fetching metadata" => palette.blue,
        "Error" => palette.danger,
        _ => palette.quiet,
    }
}

fn percent(row: &Transfer) -> String {
    format!("{:.0}%", row.progress.clamp(0., 1.) * 100.)
}

pub(crate) fn quantity(bytes: i64) -> String {
    if bytes < 1024 {
        return format!("{} B", bytes.max(0));
    }
    let (divisor, unit) = if bytes >= 1024 * 1024 * 1024 {
        (1024.0_f64.powi(3), "GiB")
    } else if bytes >= 1024 * 1024 {
        (1024.0_f64.powi(2), "MiB")
    } else {
        (1024., "KiB")
    };
    format!("{:.1} {unit}", bytes as f64 / divisor)
}

pub(crate) fn rate(bytes: i64) -> String {
    format!("{}/s", quantity(bytes))
}

pub(crate) fn row_rate(row: &Transfer) -> (Option<(&'static str, i64)>, Option<String>) {
    if row.download_rate > 0 && !row.paused && row.remaining > 0 {
        let seconds = (row.remaining - 1) / i64::from(row.download_rate) + 1;
        (
            Some(("arrow-down", row.download_rate.into())),
            Some(eta_time(seconds as u64)),
        )
    } else if row.upload_rate > 0 && !row.paused {
        (Some(("arrow-up", row.upload_rate.into())), None)
    } else {
        (None, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destination_space_rejects_old_results_even_when_the_path_is_reselected() {
        let mut sequence = 0;
        let mut dialog = SpaceCheck::default();
        let mut settings = SpaceCheck::default();
        let first = Some(PathBuf::from("first"));
        let second = Some(PathBuf::from("second"));

        assert!(dialog.request(first.clone(), &mut sequence).is_some());
        let old = sequence;
        assert!(settings.request(first.clone(), &mut sequence).is_some());
        assert!(!settings.matches(old, first.clone()));
        assert!(dialog.request(second, &mut sequence).is_some());
        assert!(dialog.request(first.clone(), &mut sequence).is_some());
        assert!(!dialog.matches(old, first.clone()));
        assert!(dialog.matches(sequence, first.clone()));
        assert!(dialog.request(first, &mut sequence).is_none());
    }

    #[test]
    fn review_tree_keeps_paths_and_indices_when_collapsing_or_searching() {
        let files = [
            ("Film/clip.mkv", 5),
            ("Film/subtitles/en.srt", 2),
            ("Film/subtitles/fr.srt", 4),
            ("Film extras/notes.txt", 0),
            ("README.txt", 7),
        ]
        .map(|(path, index)| TorrentFile {
            index,
            path: path.into(),
            size: 1,
            selected: true,
            priority: 4,
        });
        let describe = |entries: Vec<ReviewEntry<'_>>| {
            entries
                .into_iter()
                .map(|entry| match entry {
                    ReviewEntry::Folder(path, depth) => (
                        path.file_name().unwrap().to_string_lossy().into_owned(),
                        depth,
                        None,
                    ),
                    ReviewEntry::File(file, depth) => {
                        (file_parts(&file.path).0.to_owned(), depth, Some(file.index))
                    }
                })
                .collect::<Vec<_>>()
        };
        let collapsed = HashSet::from([PathBuf::from("Film/subtitles")]);
        assert_eq!(
            describe(review_tree(&files, &collapsed, "", 12)),
            [
                ("Film".into(), 0, None),
                ("clip.mkv".into(), 1, Some(5)),
                ("subtitles".into(), 1, None),
                ("Film extras".into(), 0, None),
                ("notes.txt".into(), 1, Some(0)),
                ("README.txt".into(), 0, Some(7)),
            ]
        );
        assert_eq!(
            describe(review_tree(&files, &collapsed, "fr.srt", 12)),
            [
                ("Film".into(), 0, None),
                ("subtitles".into(), 1, None),
                ("fr.srt".into(), 2, Some(4)),
            ]
        );
        assert_eq!(review_tree(&files, &HashSet::new(), "", 2).len(), 2);
    }

    #[test]
    fn transfer_graph_uses_only_samples_in_the_last_minute() {
        let start = Instant::now();
        let now = start + Duration::from_secs(80);
        let history = VecDeque::from([
            (start, 999),
            (now - RATE_WINDOW - Duration::from_millis(1), 800),
            (now - RATE_WINDOW, 100),
            (now - Duration::from_secs(9), 200),
            (now, 50),
        ]);
        let samples = download_samples(&history, now);
        assert_eq!(samples[0], 100);
        assert_eq!(samples[RATE_SAMPLES - 3], 200);
        assert_eq!(samples[RATE_SAMPLES - 2], 0);
        assert_eq!(samples[RATE_SAMPLES - 1], 50);
        assert_eq!(samples.into_iter().max(), Some(200));
        assert_eq!(
            download_samples(&history, now + RATE_WINDOW + Duration::from_millis(1)),
            [0; RATE_SAMPLES]
        );
    }

    #[test]
    fn sidebar_counts_categories_case_insensitively() {
        let options = [
            TransferOptions {
                category: "Linux images".into(),
                ..Default::default()
            },
            TransferOptions {
                category: " linux images ".into(),
                ..Default::default()
            },
            TransferOptions {
                category: "Photos, videos".into(),
                ..Default::default()
            },
            TransferOptions::default(),
        ];
        assert_eq!(
            LabelKind::Category
                .counts(options.iter())
                .collect::<Vec<_>>(),
            [
                ("linux images".into(), "Linux images", 2),
                ("photos, videos".into(), "Photos, videos", 1),
            ]
        );
        assert!(LabelKind::Category.matches(Some(&options[2]), "photos, videos"));
        assert!(!LabelKind::Category.matches(Some(&options[2]), "photos"));
        assert!(LabelKind::Category.matches(Some(&options[3]), ""));
        assert!(!LabelKind::Category.matches(None, "linux images"));
    }

    #[test]
    fn sidebar_counts_each_tag_once_per_transfer() {
        let options = [
            TransferOptions {
                tags: "LTS, lts, , mirror".into(),
                ..Default::default()
            },
            TransferOptions {
                tags: "lts,mirror archive".into(),
                ..Default::default()
            },
        ];
        assert_eq!(
            LabelKind::Tag.counts(options.iter()).collect::<Vec<_>>(),
            [
                ("lts".into(), "LTS", 2),
                ("mirror".into(), "mirror", 1),
                ("mirror archive".into(), "mirror archive", 1),
            ]
        );
        assert!(LabelKind::Tag.matches(Some(&options[1]), "mirror archive"));
        assert!(!LabelKind::Tag.matches(Some(&options[1]), "mirror"));
    }

    #[test]
    fn stall_reason_distinguishes_peers_tracker_errors_and_paused_transfers() {
        let mut row = fixture_transfer();
        row.paused = false;
        row.finished = false;
        row.state = "Waiting for peers".into();
        assert_eq!(crate::stall_reason(&row, &[]), Some("No peers found yet."));
        let trackers = [fero::Tracker {
            url: "http://127.0.0.1/announce".into(),
            tier: 0,
            next_announce_secs: -1,
            status: "Error".into(),
            error: "Connection refused".into(),
        }];
        assert!(
            crate::stall_reason(&row, &trackers)
                .unwrap()
                .contains("announces failed")
        );
        row.known_peers = 4;
        assert!(
            crate::stall_reason(&row, &[])
                .unwrap()
                .contains("none are connected")
        );
        row.state = "Fetching metadata".into();
        row.has_metadata = false;
        row.peers = 1;
        assert!(
            crate::stall_reason(&row, &[])
                .unwrap()
                .contains("send the file list")
        );
        row.paused = true;
        assert_eq!(crate::stall_reason(&row, &trackers), None);
    }

    fn fixture_transfer() -> Transfer {
        Transfer {
            id: 1,
            name: "Fixture".into(),
            progress: 1.0,
            download_rate: 0,
            upload_rate: 0,
            size: 100,
            wanted: 100,
            remaining: 0,
            peers: 0,
            known_peers: 0,
            seeds: 0,
            destination: String::new(),
            state: "Paused".into(),
            error: String::new(),
            paused: true,
            finished: true,
            has_metadata: true,
            downloaded: 100,
            uploaded: 0,
            row_pieces: Vec::new(),
        }
    }

    #[test]
    fn completed_filter_includes_finished_transfers_in_multiple_states() {
        let mut row = fixture_transfer();
        let completed = LibraryFilter::Status(COMPLETED_FILTER);
        assert!(completed.matches(&row, None));
        assert!(LibraryFilter::Status(3).matches(&row, None));
        for state in ["Seeding", "Ratio reached", "Queued"] {
            row.state = state.into();
            assert!(completed.matches(&row, None));
        }
        row.finished = false;
        assert!(!completed.matches(&row, None));
    }
}
