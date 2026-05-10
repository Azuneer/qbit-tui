use std::time::{Duration, UNIX_EPOCH};

use humansize::{format_size, DECIMAL};
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Clear, List, ListItem, Paragraph, Row, Table, Wrap},
    Frame,
};

use crate::app::{App, DetailsTab, Focus, LoginFocus, Screen, SidebarFilter};
use crate::logo;

fn format_eta(seconds: i64) -> String {
    if seconds < 0 {
        "∞".to_string()
    } else if seconds < 60 {
        format!("{}s", seconds)
    } else if seconds < 3600 {
        format!("{}m {}s", seconds / 60, seconds % 60)
    } else if seconds < 86400 {
        format!("{}h {}m", seconds / 3600, (seconds % 3600) / 60)
    } else {
        format!("{}d {}h", seconds / 86400, (seconds % 86400) / 3600)
    }
}

fn format_duration(seconds: i64) -> String {
    if seconds < 60 {
        format!("{}s", seconds)
    } else if seconds < 3600 {
        format!("{}m {}s", seconds / 60, seconds % 60)
    } else if seconds < 86400 {
        format!("{}h {}m", seconds / 3600, (seconds % 3600) / 60)
    } else {
        format!("{}d {}h", seconds / 86400, (seconds % 86400) / 3600)
    }
}

/// Map a raw qBittorrent state string to a human-readable label and color.
fn map_status(state: &str) -> (&str, Color) {
    match state {
        "error" | "missingFiles" => ("Error", Color::Red),
        "uploading" | "stalledUP" => ("Seeding", Color::Green),
        "downloading" => ("Downloading", Color::Blue),
        "stalledDL" => ("Stalled", Color::Yellow),
        "metaDL" => ("Metadata", Color::Cyan),
        "pausedUP" | "pausedDL" | "stoppedUP" | "stoppedDL" => ("Stopped", Color::Gray),
        "queuedUP" | "queuedDL" => ("Queued", Color::Magenta),
        "checkingUP" | "checkingDL" | "checkingResumeData" => ("Checking", Color::LightYellow),
        "forcedUP" => ("Forced Up", Color::LightGreen),
        "forcedDL" => ("Forced Down", Color::LightBlue),
        "moving" => ("Moving", Color::LightCyan),
        _ => (state, Color::White),
    }
}

fn focus_border(focus: Focus, current: Focus) -> Style {
    if focus == current {
        Style::default().fg(Color::White).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::DarkGray)
    }
}

/// Render the entire UI into the given frame.
/// If the add-modal is active, `cursor_pos` is filled with the screen coordinates
/// where the text cursor should be drawn.
pub fn draw(f: &mut Frame, app: &App, cursor_pos: &mut Option<(u16, u16)>) {
    if app.screen == Screen::Login {
        draw_login_screen(f, app, cursor_pos);
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Header
            Constraint::Min(5),    // Body
            Constraint::Length(5), // Footer (2 lines + borders)
        ])
        .split(f.size());

    draw_header(f, app, chunks[0]);
    draw_body(f, app, chunks[1]);
    draw_footer(f, app, chunks[2]);

    if app.show_add_modal {
        draw_add_modal(f, app, cursor_pos);
    }

    if app.show_delete_confirm {
        draw_delete_confirm(f, app);
    }
}

fn draw_header(f: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let alt_text = if app.speed_limits_mode { " [ALT]" } else { "" };
    let title = format!(" qbit-tui{} ", alt_text);

    let header_block = Block::default()
        .title(title)
        .title_alignment(Alignment::Center)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan));

    let inner = header_block.inner(area);
    f.render_widget(header_block, area);

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(33),
            Constraint::Percentage(34),
            Constraint::Percentage(33),
        ])
        .split(inner);

    let dl_text = format_size(app.transfer_info.dl_speed as u64, DECIMAL);
    let ul_text = format_size(app.transfer_info.ul_speed as u64, DECIMAL);
    let free_text = if app.transfer_info.free_space > 0 {
        format_size(app.transfer_info.free_space as u64, DECIMAL)
    } else {
        "N/A".to_string()
    };

    let dl = Paragraph::new(format!("▼ DL: {}/s", dl_text)).alignment(Alignment::Center);
    let ul = Paragraph::new(format!("▲ UL: {}/s", ul_text)).alignment(Alignment::Center);
    let free = Paragraph::new(format!("Free: {}", free_text)).alignment(Alignment::Center);

    f.render_widget(dl, cols[0]);
    f.render_widget(ul, cols[1]);
    f.render_widget(free, cols[2]);
}

fn draw_body(f: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let body_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(20), Constraint::Percentage(80)])
        .split(area);

    draw_sidebar(f, app, body_chunks[0]);

    if app.show_details {
        let right_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
            .split(body_chunks[1]);
        draw_torrent_list(f, app, right_chunks[0]);
        draw_details_panel(f, app, right_chunks[1]);
    } else {
        draw_torrent_list(f, app, body_chunks[1]);
    }
}

fn draw_sidebar(f: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let items: Vec<ListItem> = app
        .sidebar_items
        .iter()
        .enumerate()
        .map(|(i, filter)| {
            let label = match filter {
                SidebarFilter::All => "Tous".to_string(),
                SidebarFilter::Downloading => "Téléchargement".to_string(),
                SidebarFilter::Seeding => "Seeding".to_string(),
                SidebarFilter::Paused => "En Pause".to_string(),
                SidebarFilter::Error => "Erreur".to_string(),
                SidebarFilter::Category(c) => format!("📁 {}", c),
                SidebarFilter::Tag(t) => format!("🏷️  {}", t),
            };
            let style = if i == app.sidebar_selected {
                Style::default().bg(Color::DarkGray).add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            ListItem::new(label).style(style)
        })
        .collect();

    let list = List::new(items).block(
        Block::default()
            .borders(Borders::ALL)
            .title(" Filtres ")
            .border_style(focus_border(Focus::Sidebar, app.focus)),
    );

    f.render_widget(list, area);
}

fn draw_torrent_list(f: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let header_cells = ["Name", "Size", "Progress", "Status", "Ratio", "DL", "UL", "Seeds", "Leechers", "Popularity"]
        .iter()
        .map(|h| Cell::from(*h).style(Style::default().add_modifier(Modifier::BOLD)));
    let header = Row::new(header_cells)
        .style(Style::default().fg(Color::Yellow))
        .height(1);

    let filtered = app.filtered_torrents();
    let rows: Vec<Row> = filtered
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let progress = format!("{:.1}%", t.progress * 100.0);
            let size = format_size(t.size as u64, DECIMAL);
            let dl = format_size(t.dl_speed as u64, DECIMAL);
            let ul = format_size(t.ul_speed as u64, DECIMAL);
            let ratio = format!("{:.2}", t.ratio);
            let seeds = if t.num_seeds >= 0 {
                t.num_seeds.to_string()
            } else {
                "-".to_string()
            };
            let leechs = if t.num_leechs >= 0 {
                t.num_leechs.to_string()
            } else {
                "-".to_string()
            };
            let popularity = if t.popularity >= 0.0 {
                format!("{:.2}", t.popularity)
            } else {
                "-".to_string()
            };

            let (status_label, status_color) = map_status(&t.status);
            let status_cell = Cell::from(Line::from(vec![Span::styled(
                status_label,
                Style::default().fg(status_color),
            )]));

            let cells = vec![
                Cell::from(t.name.clone()),
                Cell::from(size),
                Cell::from(progress),
                status_cell,
                Cell::from(ratio),
                Cell::from(format!("{}/s", dl)),
                Cell::from(format!("{}/s", ul)),
                Cell::from(seeds),
                Cell::from(leechs),
                Cell::from(popularity),
            ];

            let style = if i == app.torrent_selected {
                Style::default()
                    .bg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };

            Row::new(cells).style(style).height(1)
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Percentage(28),
            Constraint::Length(8),
            Constraint::Length(8),
            Constraint::Length(10),
            Constraint::Length(6),
            Constraint::Length(10),
            Constraint::Length(10),
            Constraint::Length(7),
            Constraint::Length(9),
            Constraint::Length(10),
        ],
    )
    .header(header)
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(" Torrents ")
            .border_style(focus_border(Focus::TorrentList, app.focus)),
    );

    f.render_widget(table, area);
}

fn draw_details_panel(f: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let tab_label = match app.details_tab {
        DetailsTab::General => "Général",
        DetailsTab::Trackers => "Trackers",
        DetailsTab::Files => "Fichiers",
        DetailsTab::Peers => "Peers",
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .title(format!(" Détails — {} ", tab_label))
        .border_style(focus_border(Focus::DetailsPanel, app.focus));

    let inner = block.inner(area);
    f.render_widget(block, area);

    match app.details_tab {
        DetailsTab::General => draw_details_general(f, app, inner),
        DetailsTab::Trackers => draw_details_trackers(f, app, inner),
        DetailsTab::Files => draw_details_files(f, app, inner),
        DetailsTab::Peers => draw_details_peers(f, app, inner),
    }
}

fn draw_details_general(f: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    if let Some(props) = &app.properties {
        let added = UNIX_EPOCH + Duration::from_secs(props.addition_date.max(0) as u64);
        let datetime = chrono::DateTime::<chrono::Local>::from(added);
        let added_str = datetime.format("%Y-%m-%d %H:%M").to_string();

        let completion = if props.completion_date > 0 {
            let dt = UNIX_EPOCH + Duration::from_secs(props.completion_date as u64);
            chrono::DateTime::<chrono::Local>::from(dt).format("%Y-%m-%d %H:%M").to_string()
        } else {
            "Incomplete".to_string()
        };

        let creation = if props.creation_date > 0 {
            let dt = UNIX_EPOCH + Duration::from_secs(props.creation_date as u64);
            chrono::DateTime::<chrono::Local>::from(dt).format("%Y-%m-%d %H:%M").to_string()
        } else {
            "N/A".to_string()
        };

        let text = format!(
            "Hash:           {}\n\
             Name:           {}\n\
             Save Path:      {}\n\
             Download Path:  {}\n\
             Added:          {}\n\
             Completed:      {}\n\
             Created:        {} (by {})\n\
             Comment:        {}\n\
             Status:         {}\n\
             Progress:       {:.1}%\n\
             Availability:   {:.2}\n\
             ─────────────────────────────────────────\n\
             Size:           {} ({} pieces of {} each)\n\
             Downloaded:     {} (session: {})\n\
             Uploaded:       {} (session: {})\n\
             Ratio:          {:.2} / limit {:.2}\n\
             ─────────────────────────────────────────\n\
             DL Speed:       {}/s  (limit: {}/s)\n\
             UL Speed:       {}/s  (limit: {}/s)\n\
             ETA:            {}\n\
             Active:         {}\n\
             Seeding Time:   {} / limit {}\n\
             Last Activity:  {}\n\
             ─────────────────────────────────────────\n\
             Peers:          {} connected ({} seeds / {} leechs)\n\
             Swarm:          {} complete / {} incomplete\n\
             Trackers:       {}\n\
             Sequential DL:  {}",
            props.hash,
            props.name,
            props.save_path,
            if props.download_path.is_empty() { "N/A" } else { &props.download_path },
            added_str,
            completion,
            creation,
            if props.created_by.is_empty() { "Unknown" } else { &props.created_by },
            if props.comment.is_empty() { "N/A" } else { &props.comment },
            map_status(&props.state).0,
            props.progress * 100.0,
            props.availability,
            format_size(props.total_size as u64, DECIMAL),
            props.pieces_num,
            format_size(props.piece_size as u64, DECIMAL),
            format_size(props.total_downloaded as u64, DECIMAL),
            format_size(props.total_downloaded_session as u64, DECIMAL),
            format_size(props.total_uploaded as u64, DECIMAL),
            format_size(props.total_uploaded_session as u64, DECIMAL),
            props.ratio,
            props.max_ratio,
            format_size(props.dlspeed as u64, DECIMAL),
            format_size(props.download_limit as u64, DECIMAL),
            format_size(props.upspeed as u64, DECIMAL),
            format_size(props.upload_limit as u64, DECIMAL),
            format_eta(props.eta),
            format_duration(props.time_active),
            format_duration(props.seeding_time),
            format_duration(props.seeding_time_limit),
            format_duration(props.last_activity),
            props.peers,
            props.seeds,
            props.leechs,
            props.num_complete,
            props.num_incomplete,
            props.trackers_count,
            if props.sequential_download { "Yes" } else { "No" },
        );
        let par = Paragraph::new(text).wrap(Wrap { trim: true });
        f.render_widget(par, area);
    } else {
        f.render_widget(Paragraph::new("Select a torrent to see detailed properties"), area);
    }
}

fn draw_details_trackers(f: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let header_cells = ["URL", "Status", "Peers", "Seeds", "Leeches", "Msg"]
        .iter()
        .map(|h| Cell::from(*h).style(Style::default().add_modifier(Modifier::BOLD)));
    let header = Row::new(header_cells)
        .style(Style::default().fg(Color::Yellow))
        .height(1);

    let rows: Vec<Row> = app
        .trackers
        .iter()
        .map(|tr| {
            let status = match tr.status {
                0 => "Disabled",
                1 => "Not contacted",
                2 => "Working",
                3 => "Updating",
                4 => "Not working",
                _ => "Unknown",
            };
            Row::new(vec![
                Cell::from(tr.url.clone()),
                Cell::from(status),
                Cell::from(tr.num_peers.to_string()),
                Cell::from(tr.num_seeds.to_string()),
                Cell::from(tr.num_leeches.to_string()),
                Cell::from(tr.msg.clone()),
            ])
            .height(1)
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Percentage(35),
            Constraint::Length(12),
            Constraint::Length(8),
            Constraint::Length(8),
            Constraint::Length(10),
            Constraint::Percentage(25),
        ],
    )
    .header(header);

    f.render_widget(table, area);
}

fn draw_details_files(f: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let header_cells = ["Name", "Size", "Progress", "Priority", "Done"]
        .iter()
        .map(|h| Cell::from(*h).style(Style::default().add_modifier(Modifier::BOLD)));
    let header = Row::new(header_cells)
        .style(Style::default().fg(Color::Yellow))
        .height(1);

    let rows: Vec<Row> = app
        .files
        .iter()
        .map(|file| {
            let done = match file.is_seed {
                Some(true) => "Yes",
                Some(false) => "No",
                None => "?",
            };
            Row::new(vec![
                Cell::from(file.name.clone()),
                Cell::from(format_size(file.size as u64, DECIMAL)),
                Cell::from(format!("{:.1}%", file.progress * 100.0)),
                Cell::from(file.priority.to_string()),
                Cell::from(done),
            ])
            .height(1)
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Percentage(50),
            Constraint::Length(10),
            Constraint::Length(10),
            Constraint::Length(10),
            Constraint::Length(8),
        ],
    )
    .header(header);

    f.render_widget(table, area);
}

fn draw_details_peers(f: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let header_cells = ["IP:Port", "Client", "Progress", "DL", "UL", "Flags", "Files"]
        .iter()
        .map(|h| Cell::from(*h).style(Style::default().add_modifier(Modifier::BOLD)));
    let header = Row::new(header_cells)
        .style(Style::default().fg(Color::Yellow))
        .height(1);

    let rows: Vec<Row> = app
        .peers
        .iter()
        .map(|peer| {
            let ip_port = format!("{}:{}", peer.ip, peer.port);
            let progress = format!("{:.1}%", peer.progress * 100.0);
            let dl = format_size(peer.dl_speed as u64, DECIMAL);
            let ul = format_size(peer.up_speed as u64, DECIMAL);
            let client = if peer.client.is_empty() {
                "Unknown".to_string()
            } else {
                peer.client.clone()
            };
            let flags = if peer.flags.is_empty() {
                "-".to_string()
            } else {
                peer.flags.clone()
            };
            let files = if peer.files.is_empty() {
                "All".to_string()
            } else {
                peer.files.clone()
            };
            Row::new(vec![
                Cell::from(ip_port),
                Cell::from(client),
                Cell::from(progress),
                Cell::from(format!("{}/s", dl)),
                Cell::from(format!("{}/s", ul)),
                Cell::from(flags),
                Cell::from(files),
            ])
            .height(1)
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(22),
            Constraint::Length(18),
            Constraint::Length(10),
            Constraint::Length(12),
            Constraint::Length(12),
            Constraint::Length(10),
            Constraint::Percentage(20),
        ],
    )
    .header(header);

    f.render_widget(table, area);
}

fn draw_footer(f: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let status = app.status_message.as_deref().unwrap_or("Ready");

    let (help_top, help_bottom) = if app.show_delete_confirm {
        ("y: Confirm | n: Cancel", "")
    } else if app.show_add_modal {
        ("Enter: Submit | Esc: Cancel", "")
    } else if app.show_details {
        (
            "q:Quit  Tab:Focus  ↑↓:Nav  p:Pause  x:Delete  i:Details  L:Speed  a:Add  m:Magnet",
            "1:Général  2:Trackers  3:Fichiers  4:Peers  [:Prev  ]:Next",
        )
    } else {
        (
            "q:Quit  Tab:Focus  ↑↓:Nav  p:Pause  x:Delete  i:Details  L:Speed  a:Add  m:Magnet",
            "h/l:Change Focus",
        )
    };

    let footer_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan));

    let inner = footer_block.inner(area);
    f.render_widget(footer_block, area);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(inner);

    let status_par = Paragraph::new(status).alignment(Alignment::Left);
    f.render_widget(status_par, rows[0]);

    if help_bottom.is_empty() {
        let help_par = Paragraph::new(help_top).alignment(Alignment::Left);
        f.render_widget(help_par, rows[1]);
    } else {
        let help_cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(rows[1]);
        let help_par = Paragraph::new(help_top).alignment(Alignment::Left);
        f.render_widget(help_par, help_cols[0]);
        let help2_par = Paragraph::new(help_bottom).alignment(Alignment::Right);
        f.render_widget(help2_par, help_cols[1]);
    }
}

fn draw_add_modal(f: &mut Frame, app: &App, cursor_pos: &mut Option<(u16, u16)>) {
    let area = centered_rect(60, 20, f.size());
    let block = Block::default()
        .title(" Add Magnet / URL(s) ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Green));

    let inner = block.inner(area);
    f.render_widget(Clear, area);
    f.render_widget(block, area);

    let text = Paragraph::new(app.add_input.value()).wrap(Wrap { trim: true });
    f.render_widget(text, inner);

    // Position for the physical cursor
    let x = inner.x + app.add_input.visual_cursor() as u16;
    let y = inner.y;
    *cursor_pos = Some((x, y));
}

fn draw_delete_confirm(f: &mut Frame, app: &App) {
    let block = Block::default()
        .title(" Confirm Deletion ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Red));

    let text = if app.delete_with_files {
        "Delete torrent AND local files? (y/n)"
    } else {
        "Delete torrent from list? (y/n)"
    };

    let paragraph = Paragraph::new(text)
        .block(block)
        .alignment(Alignment::Center)
        .wrap(Wrap { trim: true });

    let area = centered_rect(40, 20, f.size());
    f.render_widget(Clear, area);
    f.render_widget(paragraph, area);
}

fn draw_login_screen(f: &mut Frame, app: &App, cursor_pos: &mut Option<(u16, u16)>) {
    let area = f.size();

    // Background block
    let bg = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan));
    f.render_widget(bg, area);

    let inner = area.inner(&ratatui::layout::Margin { horizontal: 2, vertical: 1 });

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage(40), // Logo
            Constraint::Length(1),      // Spacer
            Constraint::Length(3),      // URL
            Constraint::Length(3),      // Username
            Constraint::Length(3),      // Password
            Constraint::Length(3),      // Button
            Constraint::Min(1),         // Status
        ])
        .split(inner);

    // ── ASCII Logo (colored blue/cyan like qBittorrent) ───────────────
    let logo_lines: Vec<Line> = logo::LOGO
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let style = if i == 0 || i == logo::LOGO.len().saturating_sub(1) {
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::Blue)
            };
            Line::styled(*line, style)
        })
        .collect();

    let logo = Paragraph::new(logo_lines)
        .alignment(Alignment::Center);
    f.render_widget(logo, chunks[0]);

    // ── Form fields ──────────────────────────────────────────────────
    draw_login_input(f, " URL ", app.login_url_input.value(), app.login_focus == LoginFocus::Url, chunks[2]);
    draw_login_input(f, " Username ", app.login_user_input.value(), app.login_focus == LoginFocus::Username, chunks[3]);
    draw_login_input(f, " Password ", app.login_pass_input.value(), app.login_focus == LoginFocus::Password, chunks[4]);

    // Button
    let btn_style = if app.login_focus == LoginFocus::Button {
        Style::default().bg(Color::Cyan).fg(Color::Black).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::Cyan)
    };
    let btn = Paragraph::new(" [ Connect ] ")
        .alignment(Alignment::Center)
        .style(btn_style)
        .block(Block::default().borders(Borders::ALL).border_style(if app.login_focus == LoginFocus::Button { Style::default().fg(Color::Cyan) } else { Style::default().fg(Color::DarkGray) }));
    f.render_widget(btn, chunks[5]);

    // Status / Error message
    let status = app.status_message.as_deref().unwrap_or("Tab to navigate, Enter to connect");
    let status_style = if app.auth_error.is_some() {
        Style::default().fg(Color::Red)
    } else if app.authenticated {
        Style::default().fg(Color::Green)
    } else {
        Style::default().fg(Color::Gray)
    };
    let status_par = Paragraph::new(status)
        .alignment(Alignment::Center)
        .style(status_style);
    f.render_widget(status_par, chunks[6]);

    // Cursor positioning for active input
    match app.login_focus {
        LoginFocus::Url => {
            let x = chunks[2].x + 2 + app.login_url_input.visual_cursor() as u16;
            let y = chunks[2].y + 1;
            *cursor_pos = Some((x, y));
        }
        LoginFocus::Username => {
            let x = chunks[3].x + 2 + app.login_user_input.visual_cursor() as u16;
            let y = chunks[3].y + 1;
            *cursor_pos = Some((x, y));
        }
        LoginFocus::Password => {
            let x = chunks[4].x + 2 + app.login_pass_input.visual_cursor() as u16;
            let y = chunks[4].y + 1;
            *cursor_pos = Some((x, y));
        }
        LoginFocus::Button => {
            *cursor_pos = None;
        }
    }
}

fn draw_login_input(f: &mut Frame, label: &str, value: &str, focused: bool, area: ratatui::layout::Rect) {
    let border_style = if focused {
        Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    let block = Block::default()
        .title(label)
        .borders(Borders::ALL)
        .border_style(border_style);
    let inner = block.inner(area);
    f.render_widget(block, area);

    let text = Paragraph::new(value);
    f.render_widget(text, inner);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: ratatui::layout::Rect) -> ratatui::layout::Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}
