use std::time::Duration;

use tokio::sync::mpsc::{Receiver, Sender};
use tokio::time::interval;

use crate::events::{Command, NetworkEvent};
use crate::qbittorrent::QbittorrentClient;

/// Spawn the background network worker task.
pub fn spawn_network_worker(
    base_url: String,
    username: String,
    password: String,
    cmd_rx: Receiver<Command>,
    event_tx: Sender<NetworkEvent>,
) {
    tokio::spawn(async move {
        let mut client = QbittorrentClient::new(base_url, username.clone(), password.clone());
        let mut authenticated = false;

        let mut ticker = interval(Duration::from_secs(2));
        let mut cmd_rx = cmd_rx;
        let mut auth_backoff = Duration::from_secs(2);

        loop {
            tokio::select! {
                _ = ticker.tick() => {
                    if !authenticated {
                        continue;
                    }

                    if !client.is_authenticated() {
                        client.reset_session();
                        match client.login().await {
                            Ok(()) => {
                                auth_backoff = Duration::from_secs(2);
                                let _ = event_tx.send(NetworkEvent::AuthResult(Ok(()))).await;
                            }
                            Err(e) => {
                                auth_backoff = std::cmp::min(auth_backoff * 2, Duration::from_secs(60));
                                let _ = event_tx.send(NetworkEvent::AuthResult(Err(e.to_string()))).await;
                                tokio::time::sleep(auth_backoff).await;
                                continue;
                            }
                        }
                    }

                    match client.get_torrents().await {
                        Ok(mut torrents) => {
                            // Enrich torrents with properties (popularity + seed/leech counts)
                            let mut set = tokio::task::JoinSet::new();
                            for torrent in &torrents {
                                let hash = torrent.hash.clone();
                                let c = client.clone();
                                set.spawn(async move {
                                    match c.get_torrent_properties(&hash).await {
                                        Ok(props) => Some((hash, props)),
                                        Err(_) => None,
                                    }
                                });
                            }
                            while let Some(res) = set.join_next().await {
                                if let Ok(Some((hash, props))) = res {
                                    if let Some(t) = torrents.iter_mut().find(|t| t.hash == hash) {
                                        t.num_seeds = props.num_seeds;
                                        t.num_leechs = props.num_leechs;
                                        t.popularity = props.popularity;
                                    }
                                }
                            }
                            let _ = event_tx.send(NetworkEvent::TorrentList(torrents)).await;
                        }
                        Err(e) => {
                            let _ = event_tx.send(NetworkEvent::Error(e.to_string())).await;
                        }
                    }

                    match client.get_maindata_extras().await {
                        Ok((info, cats, tags)) => {
                            let _ = event_tx.send(NetworkEvent::TransferInfo(info)).await;
                            let _ = event_tx.send(NetworkEvent::Categories(cats)).await;
                            let _ = event_tx.send(NetworkEvent::Tags(tags)).await;
                        }
                        Err(e) => {
                            let _ = event_tx.send(NetworkEvent::Error(e.to_string())).await;
                        }
                    }
                }

                Some(cmd) = cmd_rx.recv() => {
                    match cmd {
                        Command::Authenticate { username, password } => {
                            client = QbittorrentClient::new(
                                client.base_url.clone(),
                                username,
                                password,
                            );
                            match client.login().await {
                                Ok(()) => {
                                    authenticated = true;
                                    let _ = event_tx.send(NetworkEvent::AuthResult(Ok(()))).await;
                                    if let Ok(mode) = client.get_speed_limits_mode().await {
                                        let _ = event_tx.send(NetworkEvent::SpeedLimitsMode(mode)).await;
                                    }
                                }
                                Err(e) => {
                                    let _ = event_tx.send(NetworkEvent::AuthResult(Err(e.to_string()))).await;
                                }
                            }
                        }
                        Command::Pause(hashes) => {
                            match client.pause_torrents(&hashes).await {
                                Ok(()) => {
                                    let _ = event_tx.send(NetworkEvent::ActionResult(Ok("Torrent(s) paused".to_string()))).await;
                                }
                                Err(e) => {
                                    let _ = event_tx.send(NetworkEvent::ActionResult(Err(e.to_string()))).await;
                                }
                            }
                        }
                        Command::Resume(hashes) => {
                            match client.resume_torrents(&hashes).await {
                                Ok(()) => {
                                    let _ = event_tx.send(NetworkEvent::ActionResult(Ok("Torrent(s) resumed".to_string()))).await;
                                }
                                Err(e) => {
                                    let _ = event_tx.send(NetworkEvent::ActionResult(Err(e.to_string()))).await;
                                }
                            }
                        }
                        Command::Delete { hashes, delete_files } => {
                            match client.delete_torrents(&hashes, delete_files).await {
                                Ok(()) => {
                                    let msg = if delete_files {
                                        "Torrent(s) and files deleted"
                                    } else {
                                        "Torrent(s) deleted"
                                    };
                                    let _ = event_tx.send(NetworkEvent::ActionResult(Ok(msg.to_string()))).await;
                                }
                                Err(e) => {
                                    let _ = event_tx.send(NetworkEvent::ActionResult(Err(e.to_string()))).await;
                                }
                            }
                        }
                        Command::AddMagnet(urls) => {
                            match client.add_torrents(&urls).await {
                                Ok(()) => {
                                    let _ = event_tx.send(NetworkEvent::ActionResult(Ok("Torrent(s) added".to_string()))).await;
                                }
                                Err(e) => {
                                    let _ = event_tx.send(NetworkEvent::ActionResult(Err(e.to_string()))).await;
                                }
                            }
                        }
                        Command::AddFile(path) => {
                            match client.add_torrent_file(&path).await {
                                Ok(()) => {
                                    let _ = event_tx.send(NetworkEvent::ActionResult(Ok("Torrent file added".to_string()))).await;
                                }
                                Err(e) => {
                                    let _ = event_tx.send(NetworkEvent::ActionResult(Err(e.to_string()))).await;
                                }
                            }
                        }
                        Command::ToggleSpeedLimits => {
                            match client.toggle_speed_limits_mode().await {
                                Ok(()) => {
                                    if let Ok(mode) = client.get_speed_limits_mode().await {
                                        let _ = event_tx.send(NetworkEvent::SpeedLimitsMode(mode)).await;
                                    }
                                    let _ = event_tx.send(NetworkEvent::ActionResult(Ok("Speed limits toggled".to_string()))).await;
                                }
                                Err(e) => {
                                    let _ = event_tx.send(NetworkEvent::ActionResult(Err(e.to_string()))).await;
                                }
                            }
                        }
                        Command::FetchTrackers(hash) => {
                            match client.get_torrent_trackers(&hash).await {
                                Ok(list) => {
                                    let _ = event_tx.send(NetworkEvent::TorrentTrackers(list)).await;
                                }
                                Err(e) => {
                                    let _ = event_tx.send(NetworkEvent::Error(e.to_string())).await;
                                }
                            }
                        }
                        Command::FetchFiles(hash) => {
                            match client.get_torrent_files(&hash).await {
                                Ok(list) => {
                                    let _ = event_tx.send(NetworkEvent::TorrentFiles(list)).await;
                                }
                                Err(e) => {
                                    let _ = event_tx.send(NetworkEvent::Error(e.to_string())).await;
                                }
                            }
                        }
                        Command::FetchProperties(hash) => {
                            match client.get_torrent_properties(&hash).await {
                                Ok(props) => {
                                    let _ = event_tx.send(NetworkEvent::TorrentProperties(props)).await;
                                }
                                Err(e) => {
                                    let _ = event_tx.send(NetworkEvent::Error(e.to_string())).await;
                                }
                            }
                        }
                        Command::FetchPeers(hash) => {
                            match client.get_torrent_peers(&hash).await {
                                Ok(list) => {
                                    let _ = event_tx.send(NetworkEvent::TorrentPeers(list)).await;
                                }
                                Err(e) => {
                                    let _ = event_tx.send(NetworkEvent::Error(e.to_string())).await;
                                }
                            }
                        }
                        Command::Shutdown => break,
                    }
                }
            }
        }
    });
}
