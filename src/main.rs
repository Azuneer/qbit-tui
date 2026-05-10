mod app;
mod events;
mod file_dialog;
mod logo;
mod network;
mod qbittorrent;
mod ui;

use std::{
    io,
    panic,
    time::Duration,
};

use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use tokio::sync::mpsc;
use tui_input::backend::crossterm::EventHandler;

use crate::app::App;
use crate::events::{Command, NetworkEvent};
use crate::network::spawn_network_worker;
use crate::ui::draw;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    setup_panic_hook();

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let base_url = std::env::var("QBIT_URL").unwrap_or_else(|_| "http://localhost:8080".to_string());
    let username = std::env::var("QBIT_USER").unwrap_or_else(|_| "admin".to_string());
    let password = std::env::var("QBIT_PASS").unwrap_or_else(|_| "adminadmin".to_string());

    let mut app = App::new(base_url.clone(), username.clone(), password.clone());

    let (cmd_tx, cmd_rx) = mpsc::channel::<Command>(100);
    let (net_tx, mut net_rx) = mpsc::channel::<NetworkEvent>(100);

    // The worker is spawned immediately but waits for an Authenticate command.
    // We pass the credentials from env so the user sees them pre-filled.
    spawn_network_worker(base_url, username, password, cmd_rx, net_tx);

    let (key_tx, mut key_rx) = mpsc::channel::<Event>(100);
    tokio::task::spawn_blocking(move || {
        loop {
            if let Ok(evt) = event::read() {
                if key_tx.blocking_send(evt).is_err() {
                    break;
                }
            }
        }
    });

    let mut ticker = tokio::time::interval(Duration::from_millis(16));

    let result = run_app(
        &mut terminal,
        &mut app,
        &mut key_rx,
        &mut net_rx,
        &cmd_tx,
        &mut ticker,
    )
    .await;

    let _ = cmd_tx.send(Command::Shutdown).await;

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;

    if let Err(err) = result {
        eprintln!("Application error: {:?}", err);
    }

    Ok(())
}

fn setup_panic_hook() {
    let original_hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, DisableMouseCapture);
        original_hook(info);
    }));
}

async fn run_app(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
    key_rx: &mut mpsc::Receiver<Event>,
    net_rx: &mut mpsc::Receiver<NetworkEvent>,
    cmd_tx: &mpsc::Sender<Command>,
    ticker: &mut tokio::time::Interval,
) -> Result<(), Box<dyn std::error::Error>> {
    while app.running {
        tokio::select! {
            _ = ticker.tick() => {
                draw_and_cursor(terminal, app)?;
            }

            Some(evt) = key_rx.recv() => {
                handle_input(evt, app, cmd_tx).await?;
                draw_and_cursor(terminal, app)?;
            }

            Some(net_evt) = net_rx.recv() => {
                app.handle_network_event(net_evt);
                // Switch from login to main on successful auth
                if app.screen == app::Screen::Login && app.authenticated {
                    app.screen = app::Screen::Main;
                }
                draw_and_cursor(terminal, app)?;
            }
        }
    }
    Ok(())
}

/// Render the frame and position the physical cursor when the add-modal is active.
fn draw_and_cursor(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &App,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cursor_pos: Option<(u16, u16)> = None;
    terminal.draw(|f| draw(f, app, &mut cursor_pos))?;
    if let Some((x, y)) = cursor_pos {
        terminal.set_cursor(x, y)?;
        terminal.show_cursor()?;
    } else {
        terminal.hide_cursor()?;
    }
    Ok(())
}

/// Send tracker/file/property fetch commands when the details panel is open.
async fn refresh_details(app: &App, cmd_tx: &mpsc::Sender<Command>) {
    if !app.show_details {
        return;
    }
    if let Some(hash) = app.selected_torrent_hash() {
        match app.details_tab {
            app::DetailsTab::General => {
                let _ = cmd_tx.send(Command::FetchProperties(hash)).await;
            }
            app::DetailsTab::Trackers => {
                let _ = cmd_tx.send(Command::FetchTrackers(hash)).await;
            }
            app::DetailsTab::Files => {
                let _ = cmd_tx.send(Command::FetchFiles(hash)).await;
            }
            app::DetailsTab::Peers => {
                let _ = cmd_tx.send(Command::FetchPeers(hash)).await;
            }
        }
    }
}

async fn handle_input(
    evt: Event,
    app: &mut App,
    cmd_tx: &mpsc::Sender<Command>,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Event::Key(key) = evt {
        if key.kind != KeyEventKind::Press {
            return Ok(());
        }

        // ── Login Screen ───────────────────────────────────────────────
        if app.screen == app::Screen::Login {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => app.quit(),
                KeyCode::Tab => {
                    app.login_focus = app.login_focus.next();
                }
                KeyCode::BackTab => {
                    app.login_focus = app.login_focus.prev();
                }
                KeyCode::Enter => {
                    if app.login_focus == app::LoginFocus::Button {
                        let url = app.login_url_input.value().to_string();
                        let user = app.login_user_input.value().to_string();
                        let pass = app.login_pass_input.value().to_string();
                        app.base_url = url.clone();
                        app.username = user.clone();
                        app.password = pass.clone();
                        app.status_message = Some("Authenticating...".to_string());
                        let _ = cmd_tx
                            .send(Command::Authenticate {
                                username: user,
                                password: pass,
                            })
                            .await;
                    } else {
                        app.login_focus = app.login_focus.next();
                    }
                }
                KeyCode::Up => {
                    app.login_focus = app.login_focus.prev();
                }
                KeyCode::Down => {
                    app.login_focus = app.login_focus.next();
                }
                _ => {
                    match app.login_focus {
                        app::LoginFocus::Url => {
                            app.login_url_input.handle_event(&evt);
                        }
                        app::LoginFocus::Username => {
                            app.login_user_input.handle_event(&evt);
                        }
                        app::LoginFocus::Password => {
                            app.login_pass_input.handle_event(&evt);
                        }
                        app::LoginFocus::Button => {}
                    }
                }
            }
            return Ok(());
        }

        // ── Add Magnet Modal ───────────────────────────────────────────
        if app.show_add_modal {
            match key.code {
                KeyCode::Esc => {
                    app.show_add_modal = false;
                    app.add_input.reset();
                }
                KeyCode::Enter => {
                    let urls = app.add_input.value().to_string();
                    if !urls.is_empty() {
                        let _ = cmd_tx.send(Command::AddMagnet(urls)).await;
                    }
                    app.show_add_modal = false;
                    app.add_input.reset();
                }
                _ => {
                    app.add_input.handle_event(&evt);
                }
            }
            return Ok(());
        }

        // ── Delete Confirmation Modal ──────────────────────────────────
        if app.show_delete_confirm {
            match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => {
                    if let Some(hash) = app.selected_torrent_hash() {
                        let _ = cmd_tx
                            .send(Command::Delete {
                                hashes: vec![hash],
                                delete_files: app.delete_with_files,
                            })
                            .await;
                    }
                    app.show_delete_confirm = false;
                }
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                    app.show_delete_confirm = false;
                }
                _ => {}
            }
            return Ok(());
        }

        // ── Normal Mode ────────────────────────────────────────────────
        match key.code {
            // Quit
            KeyCode::Char('q') => app.quit(),
            KeyCode::Char('c') if key.modifiers.contains(event::KeyModifiers::CONTROL) => {
                app.quit()
            }

            // Focus cycling
            KeyCode::Tab => app.next_focus(),
            KeyCode::BackTab => app.prev_focus(),
            KeyCode::Char('h') | KeyCode::Left => app.prev_focus(),
            KeyCode::Char('l') | KeyCode::Right => app.next_focus(),

            // Details panel toggle
            KeyCode::Char('i') => {
                app.toggle_details();
                refresh_details(app, cmd_tx).await;
            }

            // Details tabs
            KeyCode::Char('1') => {
                app.details_tab = app::DetailsTab::General;
                refresh_details(app, cmd_tx).await;
            }
            KeyCode::Char('2') => {
                app.details_tab = app::DetailsTab::Trackers;
                refresh_details(app, cmd_tx).await;
            }
            KeyCode::Char('3') => {
                app.details_tab = app::DetailsTab::Files;
                refresh_details(app, cmd_tx).await;
            }
            KeyCode::Char('4') => {
                app.details_tab = app::DetailsTab::Peers;
                refresh_details(app, cmd_tx).await;
            }
            KeyCode::Char(']') => {
                app.next_tab();
                refresh_details(app, cmd_tx).await;
            }
            KeyCode::Char('[') => {
                app.previous_tab();
                refresh_details(app, cmd_tx).await;
            }

            // Add torrent file via native file dialog
            KeyCode::Char('a') => {
                let paths = file_dialog::pick_torrent_files();
                for path in paths {
                    let _ = cmd_tx.send(Command::AddFile(path)).await;
                }
            }

            // Add magnet modal
            KeyCode::Char('m') => {
                app.show_add_modal = true;
            }

            // Toggle speed limits
            KeyCode::Char('L') => {
                let _ = cmd_tx.send(Command::ToggleSpeedLimits).await;
            }

            // Navigation depends on current focus
            KeyCode::Up | KeyCode::Char('k') => {
                match app.focus {
                    app::Focus::Sidebar => app.previous_sidebar(),
                    app::Focus::TorrentList => {
                        app.previous_torrent();
                        refresh_details(app, cmd_tx).await;
                    }
                    app::Focus::DetailsPanel => {}
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                match app.focus {
                    app::Focus::Sidebar => app.next_sidebar(),
                    app::Focus::TorrentList => {
                        app.next_torrent();
                        refresh_details(app, cmd_tx).await;
                    }
                    app::Focus::DetailsPanel => {}
                }
            }

            // Pause / Resume
            KeyCode::Char('p') => {
                if let Some(torrent) = app.selected_torrent() {
                    let hash = torrent.hash.clone();
                    if hash.is_empty() {
                        app.status_message = Some("Error: selected torrent has empty hash".to_string());
                        return Ok(());
                    }
                    let is_paused = torrent.status == "pausedDL"
                        || torrent.status == "pausedUP"
                        || torrent.status == "stoppedDL"
                        || torrent.status == "stoppedUP";
                    let (cmd, msg) = if is_paused {
                        (Command::Resume(vec![hash.clone()]), format!("Resuming {}...", &hash[..8.min(hash.len())]))
                    } else {
                        (Command::Pause(vec![hash.clone()]), format!("Pausing {}...", &hash[..8.min(hash.len())]))
                    };
                    app.status_message = Some(msg);
                    let _ = cmd_tx.send(cmd).await;
                }
            }

            // Delete
            KeyCode::Char('x') => {
                if app.selected_torrent_hash().is_some() {
                    app.show_delete_confirm = true;
                    app.delete_with_files = false;
                }
            }
            KeyCode::Delete => {
                if app.selected_torrent_hash().is_some() {
                    app.show_delete_confirm = true;
                    app.delete_with_files = false;
                }
            }
            KeyCode::Char('X') => {
                if app.selected_torrent_hash().is_some() {
                    app.show_delete_confirm = true;
                    app.delete_with_files = true;
                }
            }

            _ => {}
        }
    }
    Ok(())
}
