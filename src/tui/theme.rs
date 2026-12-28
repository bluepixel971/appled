//! Colors, the banner and the frame around every panel.

use ratatui::{
    style::{Color, Modifier, Style},
    text::Span,
    widgets::{Block, BorderType},
};

pub(super) const GREEN: Color = Color::Rgb(0, 255, 102);
pub(super) const DIM: Color = Color::Rgb(0, 120, 56);
pub(super) const RED: Color = Color::Rgb(255, 72, 88);
pub(super) const AMBER: Color = Color::Rgb(255, 190, 60);
pub(super) const TEXT: Color = Color::Rgb(186, 232, 204);
pub(super) const BACK: Color = Color::Rgb(3, 10, 6);
pub(super) const SELECTED: Color = Color::Rgb(0, 60, 28);

pub(super) const BANNER: [&str; 5] = [
    r"    _   ___ ___ _    ___ ___  ",
    r"   /_\ | _ \ _ \ |  | __|   \ ",
    r"  / _ \|  _/  _/ |__| _|| |) |",
    r" /_/ \_\_| |_| |____|___|___/ ",
    r"",
];

pub(super) fn panel(title: &str) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(DIM))
        .title(Span::styled(
            format!(" {title} "),
            Style::new().fg(GREEN).add_modifier(Modifier::BOLD),
        ))
}
