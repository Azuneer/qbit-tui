use serde::{Deserialize, Deserializer, Serialize};

/// Events sent from the Network Worker to the App via the MPSC channel.
#[derive(Debug, Clone)]
pub enum NetworkEvent {
    /// New list of torrents fetched from the API
    TorrentList(Vec<Torrent>),
    /// Global transfer info (speeds, disk space)
    TransferInfo(TransferInfo),
    /// List of categories from sync/maindata
    Categories(Vec<Category>),
    /// List of tags from sync/maindata
    Tags(Vec<String>),
    /// Current global speed limits mode (alternative = true)
    SpeedLimitsMode(bool),
    /// Authentication status changed
    AuthResult(Result<(), String>),
    /// Result of a pause/resume/delete/action
    ActionResult(Result<String, String>),
    /// Detailed trackers for a torrent
    TorrentTrackers(Vec<Tracker>),
    /// Detailed files for a torrent
    TorrentFiles(Vec<TorrentFile>),
    /// Detailed properties for a torrent
    TorrentProperties(TorrentProperties),
    /// Peers for a torrent
    TorrentPeers(Vec<Peer>),
    /// General error from the network layer
    Error(String),
}

/// Commands sent from the App to the Network Worker via the MPSC channel.
#[derive(Debug, Clone)]
pub enum Command {
    /// Authenticate with the given credentials
    Authenticate { username: String, password: String },
    /// Pause the given torrent hashes
    Pause(Vec<String>),
    /// Resume the given torrent hashes
    Resume(Vec<String>),
    /// Delete the given torrent hashes (with optional file deletion)
    Delete { hashes: Vec<String>, delete_files: bool },
    /// Add a torrent from magnet URL(s)
    AddMagnet(String),
    /// Add a torrent from a local .torrent file path
    AddFile(String),
    /// Toggle global speed limits mode
    ToggleSpeedLimits,
    /// Fetch trackers for a given hash
    FetchTrackers(String),
    /// Fetch files for a given hash
    FetchFiles(String),
    /// Fetch detailed properties for a given hash
    FetchProperties(String),
    /// Fetch peers for a given hash
    FetchPeers(String),
    /// Shutdown the network worker
    Shutdown,
}

// ── Custom deserializers ─────────────────────────────────────────────

fn deserialize_string_or_null<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value: serde_json::Value = Deserialize::deserialize(deserializer)?;
    match value {
        serde_json::Value::String(s) => Ok(s),
        serde_json::Value::Null => Ok(String::new()),
        _ => Ok(String::new()),
    }
}

/// qBittorrent sometimes returns tags as a comma-separated string (torrents/info)
/// and sometimes as an array (sync/maindata). Accept both.
fn deserialize_tags<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value: serde_json::Value = Deserialize::deserialize(deserializer)?;
    match value {
        serde_json::Value::Array(arr) => Ok(arr
            .into_iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect()),
        serde_json::Value::String(s) => {
            if s.is_empty() {
                Ok(Vec::new())
            } else {
                Ok(s.split(',').map(|t| t.trim().to_string()).collect())
            }
        }
        serde_json::Value::Null => Ok(Vec::new()),
        _ => Ok(Vec::new()),
    }
}

/// Represents a torrent as returned by the qBittorrent API.
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct Torrent {
    pub hash: String,
    pub name: String,
    #[serde(default)]
    pub size: i64,
    #[serde(default)]
    pub progress: f64,
    #[serde(rename = "state", default)]
    pub status: String,
    #[serde(default)]
    pub ratio: f64,
    #[serde(rename = "dlspeed", default)]
    pub dl_speed: i64,
    #[serde(rename = "upspeed", default)]
    pub ul_speed: i64,
    #[serde(default, deserialize_with = "deserialize_string_or_null")]
    pub category: String,
    #[serde(default, deserialize_with = "deserialize_tags")]
    pub tags: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_string_or_null")]
    pub save_path: String,
    #[serde(default)]
    pub added_on: i64,
    #[serde(default, deserialize_with = "deserialize_string_or_null")]
    pub comment: String,
    #[serde(default)]
    pub num_seeds: i64,
    #[serde(default)]
    pub num_leechs: i64,
    #[serde(default)]
    pub popularity: f64,
}

/// Global transfer information (matches `server_state` from sync/maindata).
#[derive(Debug, Clone, Deserialize, Default)]
pub struct TransferInfo {
    #[serde(default, rename = "dl_info_speed")]
    pub dl_speed: i64,
    #[serde(default, rename = "up_info_speed")]
    pub ul_speed: i64,
    #[serde(default, rename = "free_space_on_disk")]
    pub free_space: i64,
}

/// Category returned by sync/maindata.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct Category {
    #[serde(default)]
    pub name: String,
    #[serde(default, rename = "savePath")]
    pub save_path: String,
}

/// Tracker returned by /api/v2/torrents/trackers.
#[derive(Debug, Clone, Deserialize)]
pub struct Tracker {
    #[serde(default, deserialize_with = "deserialize_string_or_null")]
    pub url: String,
    #[serde(default)]
    pub status: i64,
    #[serde(default)]
    pub num_peers: i64,
    #[serde(default)]
    pub num_seeds: i64,
    #[serde(default)]
    pub num_leeches: i64,
    #[serde(default, deserialize_with = "deserialize_string_or_null")]
    pub msg: String,
}

/// File returned by /api/v2/torrents/files.
#[derive(Debug, Clone, Deserialize)]
pub struct TorrentFile {
    pub name: String,
    #[serde(default)]
    pub size: i64,
    #[serde(default)]
    pub progress: f64,
    #[serde(default)]
    pub priority: i64,
    #[serde(rename = "is_seed")]
    pub is_seed: Option<bool>,
}

/// Detailed properties returned by /api/v2/torrents/properties.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct TorrentProperties {
    pub hash: String,
    pub name: String,
    #[serde(default)]
    pub size: i64,
    #[serde(default)]
    pub progress: f64,
    #[serde(default)]
    pub dlspeed: i64,
    #[serde(default)]
    pub upspeed: i64,
    #[serde(default)]
    pub priority: i64,
    #[serde(default)]
    pub num_seeds: i64,
    #[serde(default)]
    pub num_leechs: i64,
    #[serde(default)]
    pub num_complete: i64,
    #[serde(default)]
    pub num_incomplete: i64,
    #[serde(default)]
    pub ratio: f64,
    #[serde(default)]
    pub eta: i64,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub sequential_download: bool,
    #[serde(default)]
    pub last_activity: i64,
    #[serde(default)]
    pub total_downloaded: i64,
    #[serde(default)]
    pub total_uploaded: i64,
    #[serde(default)]
    pub total_downloaded_session: i64,
    #[serde(default)]
    pub total_uploaded_session: i64,
    #[serde(default)]
    pub upload_limit: i64,
    #[serde(default)]
    pub download_limit: i64,
    #[serde(default)]
    pub time_active: i64,
    #[serde(default)]
    pub seeding_time: i64,
    #[serde(default)]
    pub seeding_time_limit: i64,
    #[serde(default)]
    pub max_ratio: f64,
    #[serde(default)]
    pub max_seeding_time: i64,
    #[serde(default)]
    pub availability: f64,
    #[serde(default, deserialize_with = "deserialize_string_or_null")]
    pub save_path: String,
    #[serde(default, deserialize_with = "deserialize_string_or_null")]
    pub download_path: String,
    #[serde(default, deserialize_with = "deserialize_string_or_null")]
    pub comment: String,
    #[serde(default)]
    pub completion_on: i64,
    #[serde(default, deserialize_with = "deserialize_string_or_null")]
    pub created_by: String,
    #[serde(default)]
    pub total_size: i64,
    #[serde(default)]
    pub piece_size: i64,
    #[serde(default)]
    pub pieces_have: i64,
    #[serde(default)]
    pub pieces_num: i64,
    #[serde(default)]
    pub is_private: bool,
    #[serde(default)]
    pub addition_date: i64,
    #[serde(default)]
    pub completion_date: i64,
    #[serde(default)]
    pub creation_date: i64,
    #[serde(default, deserialize_with = "deserialize_string_or_null")]
    pub tracker: String,
    #[serde(default)]
    pub trackers_count: i64,
    #[serde(default)]
    pub peers: i64,
    #[serde(default)]
    pub seeds: i64,
    #[serde(default)]
    pub leechs: i64,
    #[serde(default)]
    pub popularity: f64,
}

/// Peer returned by /api/v2/torrents/peers.
#[derive(Debug, Clone, Deserialize)]
pub struct Peer {
    #[serde(default, deserialize_with = "deserialize_string_or_null")]
    pub ip: String,
    #[serde(default)]
    pub port: i64,
    #[serde(default, deserialize_with = "deserialize_string_or_null")]
    pub connection: String,
    #[serde(default, deserialize_with = "deserialize_string_or_null")]
    pub flags: String,
    #[serde(default, deserialize_with = "deserialize_string_or_null")]
    pub client: String,
    #[serde(default)]
    pub progress: f64,
    #[serde(default)]
    pub dl_speed: i64,
    #[serde(default)]
    pub up_speed: i64,
    #[serde(default)]
    pub downloaded: i64,
    #[serde(default)]
    pub uploaded: i64,
    #[serde(default)]
    pub relevance: f64,
    #[serde(default, deserialize_with = "deserialize_string_or_null")]
    pub files: String,
}
