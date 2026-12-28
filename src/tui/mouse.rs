//! What clicking and scrolling does. Drawing notes where everything is.

use std::time::{Duration, Instant};

use ratatui::{
    crossterm::event::{MouseButton, MouseEvent, MouseEventKind},
    layout::{Position, Rect},
};

use super::app::{App, FILTERS, Next, TABS};

const DOUBLE_CLICK: Duration = Duration::from_millis(500);
const SCROLL: isize = 3;

/// Where things were drawn last
#[derive(Default)]
pub(super) struct Places {
    /// One for each of `TABS`
    pub(super) tabs: Vec<Rect>,
    /// The lines with the categories
    pub(super) categories: Rect,
    /// The rows of the list that are visible, by their index
    pub(super) rows: Vec<(Rect, usize)>,
    pub(super) toasts: Vec<Rect>,
    last_click: Option<(Instant, usize)>,
}

impl App {
    pub(super) fn mouse(&mut self, event: MouseEvent) -> Next {
        // These wait for keys.
        if self.sign_in.is_some() || self.confirm.is_some() {
            return Next::Stay;
        }
        let at = Position::new(event.column, event.row);
        match event.kind {
            MouseEventKind::ScrollDown => self.list().step(SCROLL),
            MouseEventKind::ScrollUp => self.list().step(-SCROLL),
            // Like the back button of a browser
            MouseEventKind::Down(MouseButton::Right) => self.device = None,
            MouseEventKind::Down(MouseButton::Left) => return self.click(at),
            _ => {}
        }
        Next::Stay
    }

    fn click(&mut self, at: Position) -> Next {
        self.searching = false;
        let last_click = self.places.last_click.take();
        if self.places.toasts.iter().any(|place| place.contains(at)) {
            self.toasts.clear();
        } else if let Some(tab) = self.places.tabs.iter().position(|tab| tab.contains(at)) {
            self.tab = TABS[tab].0;
        } else if self.places.categories.contains(at) {
            let category = usize::from(at.y - self.places.categories.y);
            if category < FILTERS.len() {
                self.set_filter(category);
            }
        } else if let Some(row) = self.row_at(at) {
            self.list().state.select(Some(row));
            if last_click.is_some_and(|(time, last)| last == row && time.elapsed() < DOUBLE_CLICK) {
                return self.enter();
            }
            self.places.last_click = Some((Instant::now(), row));
        }
        Next::Stay
    }

    fn row_at(&self, at: Position) -> Option<usize> {
        let mut rows = self.places.rows.iter();
        rows.find(|(place, _)| place.contains(at))
            .map(|(_, row)| *row)
    }
}
