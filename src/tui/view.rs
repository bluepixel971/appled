//! Draws the state. Nothing here changes it, except how far lists are scrolled.

use std::time::Duration;

use appled::jailbreak;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Cell, Clear, Paragraph, Row, Table, Wrap},
};

use super::{
    app::{App, Confirm, FILTERS, INTRO, TABS, Tab},
    sign_in::Step,
    theme::{AMBER, BACK, BANNER, DIM, GREEN, RED, SELECTED, TEXT, panel},
};
use crate::{cli::icloud, filter::Filter, output::printable};

const SIDEBAR: u16 = 20;
const TOAST_TIME: Duration = Duration::from_secs(5);

impl App {
    pub(super) fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        frame.render_widget(Block::new().style(Style::new().bg(BACK).fg(TEXT)), area);
        let time = self.start.elapsed();
        if time < INTRO {
            draw_intro(frame, area, time);
            return;
        }

        // Small windows get the content instead of the decoration.
        let banner = if area.height >= 24 {
            BANNER.len() as u16
        } else {
            0
        };
        let log = if area.height >= 16 { 5 } else { 0 };
        let [top, tabs, content, bottom, help] = Layout::vertical([
            Constraint::Length(banner),
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(log),
            Constraint::Length(1),
        ])
        .areas(area);

        let banner = Paragraph::new(BANNER.map(Line::from).to_vec());
        frame.render_widget(banner.style(Style::new().fg(GREEN)), top);
        self.places.categories = Rect::default();
        self.places.rows.clear();
        self.draw_tabs(frame, tabs, time);
        if self.has_categories() && content.width >= 4 * SIDEBAR {
            let [left, right] =
                Layout::horizontal([Constraint::Length(SIDEBAR), Constraint::Min(0)])
                    .areas(content);
            self.draw_categories(frame, left);
            self.draw_list(frame, right);
        } else {
            self.draw_list(frame, content);
        }
        self.draw_log(frame, bottom);
        self.draw_help(frame, help);
        self.draw_sign_in(frame, content);
        self.draw_toasts(frame, content);
    }

    pub(super) fn draw_tabs(&mut self, frame: &mut Frame, area: Rect, time: Duration) {
        let mut spans = Vec::new();
        let mut x = area.x;
        self.places.tabs.clear();
        for (index, (tab, name)) in TABS.iter().enumerate() {
            let style = if *tab == self.tab {
                Style::new().bg(GREEN).fg(BACK).add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(DIM)
            };
            let text = format!(" {}:{name} ", index + 1);
            let width = u16::try_from(text.len()).unwrap_or(u16::MAX);
            let place = Rect::new(x, area.y, width, 1).intersection(area);
            self.places.tabs.push(place);
            x = x.saturating_add(width + 1);
            spans.push(Span::styled(text, style));
            spans.push(Span::raw(" "));
        }
        let blink = if time.as_millis() / 500 % 2 == 0 {
            "●"
        } else {
            " "
        };
        spans.push(Span::styled(
            format!(" {blink} LIVE {} device(s)", self.found.len()),
            Style::new().fg(AMBER),
        ));
        frame.render_widget(Line::from(spans), area);
    }

    pub(super) fn draw_categories(&mut self, frame: &mut Frame, area: Rect) {
        let width = usize::from(area.width.saturating_sub(4));
        let lines: Vec<Line> = FILTERS
            .iter()
            .enumerate()
            .map(|(index, (name, kind))| {
                let count = self.count(&Filter {
                    only: kind.iter().copied().collect(),
                });
                let gap = width.saturating_sub(name.len());
                let style = if index == self.filter {
                    Style::new()
                        .bg(SELECTED)
                        .fg(GREEN)
                        .add_modifier(Modifier::BOLD)
                } else if count == 0 {
                    Style::new().fg(DIM)
                } else {
                    Style::new()
                };
                Line::styled(format!(" {name}{count:>gap$} "), style)
            })
            .collect();
        let block = panel("show");
        self.places.categories = block.inner(area);
        frame.render_widget(Paragraph::new(lines).block(block), area);
    }

    pub(super) fn draw_list(&mut self, frame: &mut Frame, area: Rect) {
        let title = match (self.tab, &self.device) {
            (Tab::Scan, _) => "devices in range".to_owned(),
            (Tab::Icloud, _) => "find my".to_owned(),
            (Tab::Updates, Some(device)) => format!("{} / {}", device.name, device.identifier),
            (Tab::Updates, None) if !self.searching && self.search.is_empty() => {
                "choose a device".to_owned()
            }
            (Tab::Updates, None) => {
                let cursor = if self.searching { "_" } else { "" };
                format!("search: {}{cursor}", self.search)
            }
            (Tab::Releases, _) => "latest releases".to_owned(),
            (Tab::Jailbreak, _) => format!("known jailbreaks, {}", jailbreak::checked()),
            (Tab::Software, _) => "apple software for windows".to_owned(),
        };
        let title = if self.filter > 0 && self.has_categories() {
            format!("{title} / {}", FILTERS[self.filter].0)
        } else {
            title
        };
        let list = self.list();
        let block = panel(&title);
        let block_inner = block.inner(area);
        if list.rows.is_empty() {
            let note = Paragraph::new(format!("\n  {}", list.note.replace('\n', "\n  ")));
            frame.render_widget(note.block(block), area);
            return;
        }
        let widths: Vec<Constraint> = (0..list.header.len())
            .map(|column| {
                let cells = list.rows.iter().map(|row| row[column].chars().count());
                let width = cells.max().unwrap_or(0).max(list.header[column].len());
                Constraint::Length(u16::try_from(width).unwrap_or(u16::MAX))
            })
            .collect();
        let columns = u16::try_from(list.header.len()).unwrap_or(1);
        let selected = list.state.selected().unwrap_or(0);
        let mut rows = Vec::new();
        // The index of the row on each line; none for headings
        let mut lines = Vec::new();
        // The table also counts the headings.
        let mut state = list.state;
        for (index, (start, heading)) in list.headings.iter().enumerate() {
            let end = list
                .headings
                .get(index + 1)
                .map_or(list.rows.len(), |next| next.0);
            let at = rows.len();
            let text = Line::from(vec![
                Span::styled(
                    heading.as_str(),
                    Style::new().fg(GREEN).add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!("  {}", end - start), Style::new().fg(DIM)),
            ]);
            let cell = Cell::from(text).column_span(columns);
            rows.push(Row::new([cell]).top_margin(u16::from(index > 0)));
            lines.push(None);
            lines.extend((*start..end).map(Some));
            rows.extend(list.rows[*start..end].iter().map(|row| to_row(row)));
            if (*start..end).contains(&selected) {
                state.select(Some(at + 1 + selected - start));
                if selected == *start {
                    // Scrolling up to the first row also shows its heading.
                    *state.offset_mut() = state.offset().min(at);
                }
            }
        }
        let table = Table::new(rows, widths)
            .header(
                Row::new(list.header.clone())
                    .style(Style::new().fg(DIM).add_modifier(Modifier::BOLD)),
            )
            .column_spacing(2)
            .row_highlight_style(Style::new().bg(SELECTED))
            .highlight_symbol("> ")
            .block(block);
        frame.render_stateful_widget(table, area, &mut state);
        *list.state.offset_mut() = state.offset();

        // The same way the table lays out its lines, below its header
        let mut places = Vec::new();
        let mut y = block_inner.y.saturating_add(1);
        for (line, row) in lines.iter().enumerate().skip(state.offset()) {
            y += u16::from(row.is_none() && line > 0);
            if y >= block_inner.bottom() {
                break;
            }
            if let Some(row) = row {
                places.push((Rect::new(block_inner.x, y, block_inner.width, 1), *row));
            }
            y += 1;
        }
        self.places.rows = places;
    }

    fn draw_sign_in(&self, frame: &mut Frame, area: Rect) {
        let Some(form) = &self.sign_in else {
            return;
        };
        let width = area.width.min(74);
        let height = area.height.min(9);
        let place = Rect::new(
            area.x + (area.width - width) / 2,
            area.y + (area.height - height) / 2,
            width,
            height,
        );
        let field = |name: &str, text: String, active: bool| {
            let cursor = if active { "_" } else { "" };
            let style = Style::new().fg(if active { GREEN } else { TEXT });
            Line::from(vec![
                Span::styled(format!("  {name:<16}"), Style::new().fg(DIM)),
                Span::styled(format!("{text}{cursor}"), style),
            ])
        };
        let mut lines = vec![
            field(
                "Apple Account",
                form.account.clone(),
                matches!(form.step, Step::Account),
            ),
            field(
                "Password",
                "•".repeat(form.password.chars().count()),
                matches!(form.step, Step::Password),
            ),
        ];
        if matches!(form.step, Step::Code(_)) {
            lines.push(field("Code", form.code.clone(), true));
        }
        lines.push(Line::default());
        lines.push(Line::styled(
            format!("  {}", printable(&form.note)),
            Style::new().fg(AMBER),
        ));
        lines.push(Line::styled(
            "  Your password goes into a proof for Apple; it is not sent or saved.",
            Style::new().fg(DIM),
        ));
        frame.render_widget(Clear, place);
        let form = Paragraph::new(lines).wrap(Wrap { trim: false });
        let style = Style::new().bg(BACK).fg(TEXT);
        frame.render_widget(form.style(style).block(panel("sign in to icloud")), place);
    }

    /// The latest messages, in the top right corner
    fn draw_toasts(&mut self, frame: &mut Frame, area: Rect) {
        self.toasts
            .retain(|toast| toast.since.elapsed() < TOAST_TIME);
        self.places.toasts.clear();
        let mut top = area.y + 1;
        for toast in self.toasts.iter().rev().take(3) {
            let width = toast.body.chars().count().max(toast.title.len() + 2) + 4;
            let width = u16::try_from(width)
                .unwrap_or(u16::MAX)
                .min(area.width.saturating_sub(2));
            let place = Rect::new(area.right().saturating_sub(width + 1), top, width, 3);
            if place.bottom() > area.bottom() || width < 8 {
                return;
            }
            let body = Paragraph::new(format!(" {}", toast.body));
            let style = Style::new().bg(SELECTED).fg(TEXT);
            frame.render_widget(Clear, place);
            frame.render_widget(body.style(style).block(panel(&toast.title)), place);
            self.places.toasts.push(place);
            top += 3;
        }
    }

    pub(super) fn draw_log(&self, frame: &mut Frame, area: Rect) {
        let height = usize::from(area.height.saturating_sub(2));
        let skip = self.log.len().saturating_sub(height);
        let lines: Vec<Line> = self
            .log
            .iter()
            .skip(skip)
            .map(|(time, line)| {
                let color = match line.split(' ').next() {
                    Some("-" | "error:") => RED,
                    Some("warning:") => AMBER,
                    _ => GREEN,
                };
                Line::from(vec![
                    Span::styled(
                        format!("[{:>7.1}] ", time.as_secs_f32()),
                        Style::new().fg(DIM),
                    ),
                    Span::styled(line.as_str(), Style::new().fg(color)),
                ])
            })
            .collect();
        frame.render_widget(Paragraph::new(lines).block(panel("log")), area);
    }

    pub(super) fn draw_help(&self, frame: &mut Frame, area: Rect) {
        let question = match &self.confirm {
            Some(Confirm::Sound(_, device)) => {
                Some(format!("play a sound on {}?", icloud::label(device)))
            }
            Some(Confirm::SignOut(profile)) => Some(format!("sign out of account {profile}?")),
            None => None,
        };
        if let Some(question) = question {
            let line = Line::styled(format!(" {question} [y/n]"), Style::new().fg(AMBER));
            frame.render_widget(line, area);
            return;
        }
        if let Some(form) = &self.sign_in {
            let keys = match form.step {
                Step::Account => "[enter] next  [esc] cancel",
                Step::Password => "[enter] sign in  [↑] change account  [esc] cancel",
                Step::Waiting => "one moment",
                Step::Code(_) => {
                    "[enter] confirm  [tab] text message  [ctrl+r] send again  [esc] cancel"
                }
            };
            frame.render_widget(Line::styled(format!(" {keys}"), Style::new().fg(DIM)), area);
            return;
        }
        let keys = match self.tab {
            _ if self.searching => "type to search  [enter] done  [esc] clear",
            Tab::Scan => "[enter] show updates",
            Tab::Icloud => "[a] sign in  [c] create account  [s] sound  [x] sign out  [r] reload",
            Tab::Updates if self.device.is_some() => "[esc] back  [r] reload",
            Tab::Updates => "[/] search  [enter] show updates",
            Tab::Releases => "[r] reload",
            Tab::Jailbreak => "[enter] open the tool's website",
            Tab::Software => "[enter] install  [x] remove  [r] reload",
        };
        let categories = if self.has_categories() {
            "  [←→] category"
        } else {
            ""
        };
        let notify = if self.settings.notifications {
            "on"
        } else {
            "off"
        };
        let text =
            format!(" {keys}{categories}  [↑↓] move  [1-6] tab  [n] notify {notify}  [q] quit");
        frame.render_widget(Line::styled(text, Style::new().fg(DIM)), area);
    }
}

fn to_row(row: &[String]) -> Row<'_> {
    Row::new(row.iter().map(|cell| {
        Cell::from(cell.as_str()).style(match cell.as_str() {
            "no" | "none" | "offline" | "recovery" | "DFU" => Style::new().fg(RED),
            "available" | "online" => Style::new().fg(GREEN),
            "some versions" => Style::new().fg(AMBER),
            "-" | "unavailable" => Style::new().fg(DIM),
            _ => Style::new(),
        })
    }))
}

/// Falling characters, with the banner on top
fn draw_intro(frame: &mut Frame, area: Rect, time: Duration) {
    const GLYPHS: &[u8] = b"0123456789ABCDEF<>/\\|=+*#$%&";
    let tick = usize::try_from(time.as_millis() / 60).unwrap_or(0);
    let height = usize::from(area.height).max(1);
    let buffer = frame.buffer_mut();
    for x in 0..usize::from(area.width) {
        // Scrambles the column number, so that neighbours look unrelated.
        let seed = x.wrapping_mul(2_654_435_761) >> 7;
        let head = (tick * (1 + seed % 3) + seed) % (height * 2);
        for trail in 0..8 {
            let Some(y) = head.checked_sub(trail).filter(|y| *y < height) else {
                continue;
            };
            let glyph = GLYPHS[(seed + y * 7 + tick) % GLYPHS.len()] as char;
            let color = match trail {
                0 => Color::Rgb(200, 255, 220),
                1..=3 => GREEN,
                _ => DIM,
            };
            if let Some(cell) = buffer.cell_mut((area.x + x as u16, area.y + y as u16)) {
                cell.set_char(glyph).set_fg(color);
            }
        }
    }
    let width = BANNER[0].len() as u16;
    let banner = area.centered(
        Constraint::Length(width),
        Constraint::Length(BANNER.len() as u16),
    );
    frame.render_widget(Clear, banner);
    let style = Style::new().fg(GREEN).bg(BACK).add_modifier(Modifier::BOLD);
    frame.render_widget(
        Paragraph::new(BANNER.map(Line::from).to_vec()).style(style),
        banner,
    );
}
