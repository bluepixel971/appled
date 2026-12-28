//! Draws the state. Nothing here changes it, except how far lists are scrolled.

use std::time::Duration;

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Cell, Clear, Paragraph, Row, Table},
};

use super::{
    app::{App, FILTERS, INTRO, TABS, Tab},
    theme::{AMBER, BACK, BANNER, DIM, GREEN, RED, SELECTED, TEXT, panel},
};
use crate::{cli::icloud, filter::Filter};

const SIDEBAR: u16 = 20;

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
    }

    pub(super) fn draw_tabs(&self, frame: &mut Frame, area: Rect, time: Duration) {
        let mut spans = Vec::new();
        for (index, (tab, name)) in TABS.iter().enumerate() {
            let style = if *tab == self.tab {
                Style::new().bg(GREEN).fg(BACK).add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(DIM)
            };
            spans.push(Span::styled(format!(" {}:{name} ", index + 1), style));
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

    pub(super) fn draw_categories(&self, frame: &mut Frame, area: Rect) {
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
        frame.render_widget(Paragraph::new(lines).block(panel("show")), area);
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
            (Tab::Jailbreak, _) => "jailbreak support, 28 december 2026".to_owned(),
            (Tab::Install, _) => "apple software for windows".to_owned(),
        };
        let title = if self.filter > 0 && self.has_categories() {
            format!("{title} / {}", FILTERS[self.filter].0)
        } else {
            title
        };
        let list = self.list();
        let block = panel(&title);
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
        if let Some((_, device)) = &self.confirm_sound {
            let question = format!(" play a sound on {}? [y/n]", icloud::label(device));
            frame.render_widget(Line::styled(question, Style::new().fg(AMBER)), area);
            return;
        }
        let keys = match self.tab {
            _ if self.searching => "type to search  [enter] done  [esc] clear",
            Tab::Scan => "[enter] show updates",
            Tab::Icloud => "[s] play sound  [a] add account  [r] reload",
            Tab::Updates if self.device.is_some() => "[esc] back  [r] reload",
            Tab::Updates => "[/] search  [enter] show updates",
            Tab::Releases => "[r] reload",
            Tab::Jailbreak => "[enter] open the tool's website",
            Tab::Install => "[enter] install",
        };
        let categories = if self.has_categories() {
            "  [←→] category"
        } else {
            ""
        };
        let text = format!(" {keys}{categories}  [↑↓] move  [1-6] tab  [q] quit");
        frame.render_widget(Line::styled(text, Style::new().fg(DIM)), area);
    }
}

fn to_row(row: &[String]) -> Row<'_> {
    Row::new(row.iter().map(|cell| {
        Cell::from(cell.as_str()).style(match cell.as_str() {
            "no" | "none" | "offline" | "recovery" | "DFU" => Style::new().fg(RED),
            "-" => Style::new().fg(DIM),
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
