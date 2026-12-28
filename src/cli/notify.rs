//! `notify`: tells on the desktop what happens to devices and what Apple releases

use std::{
    io::{self, Write},
    thread,
    time::{Duration, Instant},
};

use appled::ipsw::Client;

use crate::{
    Result,
    devices::{Event, POLL_INTERVAL, Watcher},
    filter::Filter,
    notify::{self, News, summary},
};

const RELEASES_INTERVAL: Duration = Duration::from_secs(30 * 60);

#[derive(clap::Args)]
pub struct Options {
    /// Only show an example, to see whether notifications work
    #[arg(long)]
    test: bool,
    #[command(flatten)]
    filter: Filter,
}

pub fn run(client: &Client, options: &Options) -> Result<()> {
    if options.test {
        notify::show("appled", "Notifications work.")?;
        println!("Sent a notification. If none appeared, check the system's do-not-disturb mode.");
        return Ok(());
    }
    println!("Notifying about devices and Apple releases. Press Ctrl+C to stop.");
    let mut watcher = Watcher::new(client, options.filter.clone());
    let mut news = News::default();
    let mut next_look = Instant::now();
    loop {
        for event in watcher.poll().1 {
            match &event {
                Event::Warning(_) => eprintln!("{event}"),
                Event::Connected(device) => tell("Connected", device)?,
                Event::Disconnected(device) => tell("Disconnected", device)?,
            }
        }
        if Instant::now() >= next_look {
            next_look = Instant::now() + RELEASES_INTERVAL;
            match client.releases() {
                Ok(days) => {
                    let releases = days
                        .iter()
                        .flat_map(|day| &day.releases)
                        .filter(|release| options.filter.allows_systems(&release.systems));
                    let new = news.update(releases);
                    if !new.is_empty() {
                        tell("New from Apple", &summary(&new))?;
                    }
                }
                Err(err) => eprintln!("warning: {err}"),
            }
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn tell(title: &str, body: &str) -> Result<()> {
    writeln!(io::stdout(), "{title}: {body}")?;
    if let Err(err) = notify::show(title, body) {
        eprintln!("warning: {err}");
    }
    Ok(())
}
