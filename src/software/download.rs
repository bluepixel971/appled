//! Downloads from Apple, with a progress bar.

use std::{
    fs::File,
    io::{self, IsTerminal, Read, Write},
    path::Path,
    time::{Duration, Instant},
};

use ureq::Agent;

use crate::Result;

const TIMEOUT: Duration = Duration::from_secs(60 * 60);

/// Whether the address leads to Apple itself.
pub fn is_apple(url: &str) -> bool {
    url.parse::<ureq::http::Uri>().is_ok_and(|uri| {
        uri.host()
            .is_some_and(|host| host == "apple.com" || host.ends_with(".apple.com"))
    })
}

pub fn download(url: &str, target: &Path) -> Result<()> {
    let config = Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .timeout_connect(Some(Duration::from_secs(30)))
        .user_agent(concat!("appled/", env!("CARGO_PKG_VERSION")))
        .build();
    let agent: Agent = config.into();
    let mut response = agent
        .get(url)
        .call()
        .map_err(|err| format!("download failed: {err}"))?;
    let total = response.body().content_length();
    let mut reader = response.body_mut().as_reader();
    let mut file = File::create(target)?;
    let mut buffer = vec![0; 256 * 1024];
    let mut done = 0u64;
    let mut progress = Progress::new(total);
    loop {
        let count = reader
            .read(&mut buffer)
            .map_err(|err| format!("download failed: {err}"))?;
        if count == 0 {
            break;
        }
        file.write_all(&buffer[..count])?;
        done += count as u64;
        progress.show(done);
    }
    progress.finish(done);
    if total.is_some_and(|total| total != done) {
        return Err("the download is incomplete".into());
    }
    Ok(())
}

struct Progress {
    total: Option<u64>,
    shown: Instant,
    visible: bool,
}

impl Progress {
    fn new(total: Option<u64>) -> Self {
        Self {
            total,
            shown: Instant::now(),
            visible: io::stderr().is_terminal(),
        }
    }

    fn show(&mut self, done: u64) {
        if self.visible && self.shown.elapsed() > Duration::from_millis(100) {
            self.shown = Instant::now();
            self.draw(done);
        }
    }

    fn finish(&self, done: u64) {
        if self.visible {
            self.draw(done);
            eprintln!();
        }
    }

    fn draw(&self, done: u64) {
        const WIDTH: u64 = 30;
        let megabytes = done / 1_000_000;
        match self.total.filter(|total| *total > 0) {
            Some(total) => {
                let filled = (done * WIDTH / total).min(WIDTH) as usize;
                eprint!(
                    "\r[{}{}] {:3}%  {megabytes} / {} MB",
                    "#".repeat(filled),
                    ".".repeat(WIDTH as usize - filled),
                    done * 100 / total,
                    total / 1_000_000
                );
            }
            None => eprint!("\r{megabytes} MB"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_trusts_apple() {
        assert!(is_apple("https://secure-appldnld.apple.com/x.exe"));
        for bad in [
            "https://apple.com.evil.net/x",
            "https://evilapple.com/x",
            "https://apple.com@evil.net/x",
            "x",
        ] {
            assert!(!is_apple(bad), "{bad}");
        }
    }
}
