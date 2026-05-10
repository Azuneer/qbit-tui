use tui_input::Input;

use crate::events::{
    Category, NetworkEvent, Peer, Torrent, TorrentFile, TorrentProperties, Tracker, TransferInfo,
};

/// Current high-level screen of the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Login,
    Main,
}

/// Focus within the login screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginFocus {
    Url,
    Username,
    Password,
    Button,
}

impl LoginFocus {
    pub fn next(self) -> Self {
        match self {
            LoginFocus::Url => LoginFocus::Username,
            LoginFocus::Username => LoginFocus::Password,
            LoginFocus::Password => LoginFocus::Button,
            LoginFocus::Button => LoginFocus::Url,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            LoginFocus::Url => LoginFocus::Button,
            LoginFocus::Username => LoginFocus::Url,
            LoginFocus::Password => LoginFocus::Username,
            LoginFocus::Button => LoginFocus::Password,
        }
    }
}

/// Which UI panel currently holds the keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Sidebar,
    TorrentList,
    DetailsPanel,
}

/// Which filter is currently selected in the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SidebarFilter {
    All,
    Downloading,
    Seeding,
    Paused,
    Error,
    Category(String),
    Tag(String),
}

/// Active tab inside the details panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailsTab {
    General,
    Trackers,
    Files,
    Peers,
}

impl DetailsTab {
    pub fn next(self) -> Self {
        match self {
            DetailsTab::General => DetailsTab::Trackers,
            DetailsTab::Trackers => DetailsTab::Files,
            DetailsTab::Files => DetailsTab::Peers,
            DetailsTab::Peers => DetailsTab::General,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            DetailsTab::General => DetailsTab::Peers,
            DetailsTab::Trackers => DetailsTab::General,
            DetailsTab::Files => DetailsTab::Trackers,
            DetailsTab::Peers => DetailsTab::Files,
        }
    }
}

/// Global application state. Owned by the main thread, updated via NetworkEvents.
pub struct App {
    pub running: bool,
    pub screen: Screen,
    pub authenticated: bool,
    pub auth_error: Option<String>,

    // Login screen state
    pub login_url_input: Input,
    pub login_user_input: Input,
    pub login_pass_input: Input,
    pub login_focus: LoginFocus,

    // Raw data from API
    pub torrents: Vec<Torrent>,
    pub categories: Vec<Category>,
    pub tags: Vec<String>,
    pub transfer_info: TransferInfo,
    pub speed_limits_mode: bool,

    // Sidebar state
    pub focus: Focus,
    pub sidebar_items: Vec<SidebarFilter>,
    pub sidebar_selected: usize,

    // Torrent list state
    pub torrent_selected: usize,

    // Details panel state
    pub show_details: bool,
    pub details_tab: DetailsTab,
    pub trackers: Vec<Tracker>,
    pub files: Vec<TorrentFile>,
    pub properties: Option<TorrentProperties>,
    pub peers: Vec<Peer>,

    // Add modal state
    pub show_add_modal: bool,
    pub add_input: Input,

    // Delete modal state
    pub show_delete_confirm: bool,
    pub delete_with_files: bool,

    // Status bar
    pub status_message: Option<String>,

    // Credentials (kept for re-auth if needed)
    pub base_url: String,
    pub username: String,
    pub password: String,
}

impl App {
    pub fn new(base_url: String, username: String, password: String) -> Self {
        Self {
            running: true,
            screen: Screen::Login,
            authenticated: false,
            auth_error: None,

            login_url_input: Input::new(base_url.clone()),
            login_user_input: Input::new(username.clone()),
            login_pass_input: Input::new(password.clone()),
            login_focus: LoginFocus::Url,

            torrents: Vec::new(),
            categories: Vec::new(),
            tags: Vec::new(),
            transfer_info: TransferInfo::default(),
            speed_limits_mode: false,

            focus: Focus::TorrentList,
            sidebar_items: vec![
                SidebarFilter::All,
                SidebarFilter::Downloading,
                SidebarFilter::Seeding,
                SidebarFilter::Paused,
                SidebarFilter::Error,
            ],
            sidebar_selected: 0,

            torrent_selected: 0,

            show_details: false,
            details_tab: DetailsTab::General,
            trackers: Vec::new(),
            files: Vec::new(),
            properties: None,
            peers: Vec::new(),

            show_add_modal: false,
            add_input: Input::default(),

            show_delete_confirm: false,
            delete_with_files: false,

            status_message: Some("Enter credentials and press Enter".to_string()),
            base_url,
            username,
            password,
        }
    }

    /// Rebuild sidebar items whenever categories/tags change.
    pub fn rebuild_sidebar(&mut self) {
        let mut items = vec![
            SidebarFilter::All,
            SidebarFilter::Downloading,
            SidebarFilter::Seeding,
            SidebarFilter::Paused,
            SidebarFilter::Error,
        ];
        for cat in &self.categories {
            items.push(SidebarFilter::Category(cat.name.clone()));
        }
        for tag in &self.tags {
            items.push(SidebarFilter::Tag(tag.clone()));
        }
        self.sidebar_items = items;
        self.sidebar_selected = self.sidebar_selected.min(self.sidebar_items.len().saturating_sub(1));
    }

    /// Return the torrents visible after applying the current sidebar filter.
    pub fn filtered_torrents(&self) -> Vec<&Torrent> {
        let filter = self.sidebar_items.get(self.sidebar_selected);
        self.torrents
            .iter()
            .filter(|t| match filter {
                Some(SidebarFilter::All) => true,
                Some(SidebarFilter::Downloading) => {
                    t.status == "downloading"
                        || t.status == "stalledDL"
                        || t.status == "metaDL"
                        || t.status == "forcedDL"
                }
                Some(SidebarFilter::Seeding) => {
                    t.status == "uploading"
                        || t.status == "stalledUP"
                        || t.status == "forcedUP"
                }
                Some(SidebarFilter::Paused) => {
                    t.status == "pausedUP" || t.status == "pausedDL"
                        || t.status == "stoppedUP" || t.status == "stoppedDL"
                }
                Some(SidebarFilter::Error) => {
                    t.status == "error" || t.status == "missingFiles"
                }
                Some(SidebarFilter::Category(c)) => &t.category == c,
                Some(SidebarFilter::Tag(tag)) => t.tags.contains(tag),
                None => true,
            })
            .collect()
    }

    /// Get the hash of the torrent currently selected in the *filtered* list.
    pub fn selected_torrent_hash(&self) -> Option<String> {
        let filtered = self.filtered_torrents();
        filtered.get(self.torrent_selected).map(|t| t.hash.clone())
    }

    /// Get the currently selected torrent (filtered view).
    pub fn selected_torrent(&self) -> Option<&Torrent> {
        let filtered = self.filtered_torrents();
        filtered.get(self.torrent_selected).copied()
    }

    /// Process an incoming NetworkEvent and mutate state accordingly.
    pub fn handle_network_event(&mut self, event: NetworkEvent) {
        match event {
            NetworkEvent::TorrentList(list) => {
                self.torrents = list;
                let count = self.filtered_torrents().len();
                if count > 0 {
                    self.torrent_selected = self.torrent_selected.min(count - 1);
                } else {
                    self.torrent_selected = 0;
                }
            }
            NetworkEvent::TransferInfo(info) => {
                self.transfer_info = info;
            }
            NetworkEvent::Categories(cats) => {
                self.categories = cats;
                self.rebuild_sidebar();
            }
            NetworkEvent::Tags(tags) => {
                self.tags = tags;
                self.rebuild_sidebar();
            }
            NetworkEvent::SpeedLimitsMode(mode) => {
                self.speed_limits_mode = mode;
            }
            NetworkEvent::AuthResult(Ok(())) => {
                self.authenticated = true;
                self.auth_error = None;
                self.status_message = Some("Connected".to_string());
            }
            NetworkEvent::AuthResult(Err(e)) => {
                self.authenticated = false;
                self.auth_error = Some(e.clone());
                self.status_message = Some(format!("Auth error: {}", e));
            }
            NetworkEvent::ActionResult(Ok(msg)) => {
                self.status_message = Some(msg);
            }
            NetworkEvent::ActionResult(Err(e)) => {
                self.status_message = Some(format!("Action failed: {}", e));
            }
            NetworkEvent::TorrentTrackers(list) => {
                self.trackers = list;
            }
            NetworkEvent::TorrentFiles(list) => {
                self.files = list;
            }
            NetworkEvent::TorrentProperties(props) => {
                self.properties = Some(props);
            }
            NetworkEvent::TorrentPeers(list) => {
                self.peers = list;
            }
            NetworkEvent::Error(e) => {
                self.status_message = Some(format!("Network error: {}", e));
            }
        }
    }

    // ── Navigation helpers ──────────────────────────────────────────────

    pub fn next_focus(&mut self) {
        self.focus = match self.focus {
            Focus::Sidebar => Focus::TorrentList,
            Focus::TorrentList if self.show_details => Focus::DetailsPanel,
            Focus::TorrentList => Focus::Sidebar,
            Focus::DetailsPanel => Focus::Sidebar,
        };
    }

    pub fn prev_focus(&mut self) {
        self.focus = match self.focus {
            Focus::Sidebar => {
                if self.show_details {
                    Focus::DetailsPanel
                } else {
                    Focus::TorrentList
                }
            }
            Focus::TorrentList => Focus::Sidebar,
            Focus::DetailsPanel => Focus::TorrentList,
        };
    }

    pub fn next_sidebar(&mut self) {
        if !self.sidebar_items.is_empty() {
            self.sidebar_selected = (self.sidebar_selected + 1) % self.sidebar_items.len();
            self.torrent_selected = 0;
        }
    }

    pub fn previous_sidebar(&mut self) {
        if !self.sidebar_items.is_empty() {
            self.sidebar_selected = self.sidebar_selected.saturating_sub(1);
            self.torrent_selected = 0;
        }
    }

    pub fn next_torrent(&mut self) {
        let count = self.filtered_torrents().len();
        if count > 0 {
            self.torrent_selected = (self.torrent_selected + 1) % count;
        }
    }

    pub fn previous_torrent(&mut self) {
        let count = self.filtered_torrents().len();
        if count > 0 {
            self.torrent_selected = self.torrent_selected.saturating_sub(1);
        }
    }

    pub fn next_tab(&mut self) {
        self.details_tab = self.details_tab.next();
    }

    pub fn previous_tab(&mut self) {
        self.details_tab = self.details_tab.prev();
    }

    pub fn toggle_details(&mut self) {
        self.show_details = !self.show_details;
        if self.show_details {
            self.focus = Focus::DetailsPanel;
        } else {
            self.focus = Focus::TorrentList;
        }
    }

    pub fn quit(&mut self) {
        self.running = false;
    }
}
