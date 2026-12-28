//! A table with headings that can be scrolled.

use ratatui::widgets::TableState;

use crate::output::printable;

/// Rows under a heading
pub(super) type Group = (String, Vec<Vec<String>>);

/// A table that can be scrolled, and what to say while it is empty
pub(super) struct List {
    pub(super) header: Vec<&'static str>,
    pub(super) rows: Vec<Vec<String>>,
    /// The headings, each with the index of the first row below it
    pub(super) headings: Vec<(usize, String)>,
    /// Counts only `rows`, not the headings
    pub(super) state: TableState,
    pub(super) note: String,
}

impl List {
    pub(super) fn new(header: &[&'static str], note: &str) -> Self {
        Self {
            header: header.to_vec(),
            rows: Vec::new(),
            headings: Vec::new(),
            state: TableState::default(),
            note: note.to_owned(),
        }
    }

    pub(super) fn set(&mut self, groups: Vec<Group>) {
        self.rows.clear();
        self.headings.clear();
        for (heading, rows) in groups {
            if rows.is_empty() {
                continue;
            }
            self.headings.push((self.rows.len(), heading));
            // Names come from devices and networks.
            self.rows.extend(
                rows.iter()
                    .map(|row| row.iter().map(|cell| printable(cell)).collect()),
            );
        }
        let last = self.rows.len().checked_sub(1);
        self.state
            .select(last.map(|last| self.state.selected().unwrap_or(0).min(last)));
    }

    pub(super) fn step(&mut self, by: isize) {
        if let Some(last) = self.rows.len().checked_sub(1) {
            let now = self.state.selected().unwrap_or(0);
            self.state
                .select(Some(now.saturating_add_signed(by).min(last)));
        }
    }
}

/// Puts neighbours with the same heading together.
pub(super) fn grouped(rows: impl Iterator<Item = (String, Vec<String>)>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for (heading, row) in rows {
        match groups.last_mut() {
            Some((last, rows)) if *last == heading => rows.push(row),
            _ => groups.push((heading, vec![row])),
        }
    }
    groups
}
