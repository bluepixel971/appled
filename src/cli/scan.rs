//! `scan`: devices on USB and Wi-Fi

use std::{
    io::{self, Write},
    thread,
    time::Duration,
};

use appled::{detect::Scanner, ipsw::Client};
use ratatui::crossterm::{cursor, queue, terminal};

use crate::{
    Result,
    devices::{Event, Found, HEADER, POLL_INTERVAL, Watcher, find},
    filter::Filter,
    output::{format_table, print_json, print_table},
};

pub fn once(client: &Client, listen: Duration, filter: &Filter, json: bool) -> Result<()> {
    if !json {
        eprintln!(
            "Looking for Apple devices on USB and Wi-Fi ({} s)...",
            listen.as_secs()
        );
    }
    let (mut found, warnings) = find(client, listen);
    for warning in warnings {
        eprintln!("warning: {warning}");
    }
    let total = found.len();
    found.retain(|found| found.passes(filter));
    let hidden = total - found.len();
    if json {
        return print_json(&found);
    }
    if hidden > 0 {
        eprintln!("{hidden} other device(s) hidden by --only");
    }
    if found.is_empty() && hidden > 0 {
        return Ok(());
    }
    if found.is_empty() {
        println!("No Apple devices found. Unlock the device, and check the cable or Wi-Fi.");
        return Ok(());
    }
    print_table(HEADER, found.iter().map(Found::row))
}

/// Reports what is present until nobody reads it anymore.
pub fn stream() -> Result<()> {
    let mut scanner = Scanner::new();
    loop {
        writeln!(io::stdout(), "{}", serde_json::to_string(&scanner.poll())?)?;
        thread::sleep(POLL_INTERVAL);
    }
}

/// Keeps a table of the present devices at the bottom of the terminal, and logs
/// what changes above it. Runs until interrupted.
pub fn live(client: &Client, filter: &Filter) -> Result<()> {
    let mut watcher = Watcher::new(client, filter.clone());
    let mut screen = Screen::default();
    loop {
        let (found, log) = watcher.poll();
        let mut table = if found.is_empty() {
            vec!["No matching devices yet. Plug one in and unlock it.".to_owned()]
        } else {
            format_table(HEADER, found.iter().map(Found::row))
        };
        table.push(String::new());
        table.push("Watching USB and Wi-Fi. Press Ctrl+C to quit.".to_owned());
        screen.update(&log, table)?;
        thread::sleep(POLL_INTERVAL);
    }
}

/// The part of the terminal that is redrawn in place
#[derive(Default)]
struct Screen {
    shown: Vec<String>,
}

impl Screen {
    fn update(&mut self, log: &[Event], mut table: Vec<String>) -> io::Result<()> {
        // A wrapped line would take up more rows than are erased later.
        let width = terminal::size().map_or(80, |(columns, _)| usize::from(columns));
        for line in &mut table {
            *line = line.chars().take(width.saturating_sub(1)).collect();
        }
        if log.is_empty() && table == self.shown {
            return Ok(());
        }
        let mut out = io::stdout().lock();
        if !self.shown.is_empty() {
            let rows = u16::try_from(self.shown.len()).unwrap_or(u16::MAX);
            queue!(
                out,
                cursor::MoveToPreviousLine(rows),
                terminal::Clear(terminal::ClearType::FromCursorDown)
            )?;
        }
        for event in log {
            writeln!(out, "{event}")?;
        }
        for line in &table {
            writeln!(out, "{line}")?;
        }
        out.flush()?;
        self.shown = table;
        Ok(())
    }
}
