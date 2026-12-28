//! The full-screen interface. Slow work runs in threads that report back over a
//! channel, so the screen always reacts to keys.

mod app;
mod keys;
mod list;
mod lists;
mod rows;
mod theme;
mod view;
mod work;

use std::{
    io,
    sync::mpsc::{self, Receiver},
    time::Duration,
};

use appled::ipsw::Client;
use ratatui::{
    DefaultTerminal,
    crossterm::event::{self, Event, KeyEventKind},
};

use crate::{
    Result,
    cli::{auth, icloud},
    software,
};
use app::{App, INTRO, Message, Next, Outside};

const FRAME: Duration = Duration::from_millis(80);

pub fn run() -> Result<()> {
    let (sender, receiver) = mpsc::channel();
    let mut app = App::new(sender);
    app.watch_devices();
    app.load_icloud();
    app.load_catalog();
    app.load_releases();
    app.load_itunes();

    let mut terminal = ratatui::init();
    let result = app.main_loop(&mut terminal, &receiver);
    ratatui::restore();
    result
}

impl App {
    fn main_loop(
        &mut self,
        terminal: &mut DefaultTerminal,
        receiver: &Receiver<Message>,
    ) -> Result<()> {
        loop {
            while let Ok(message) = receiver.try_recv() {
                self.receive(message);
            }
            terminal.draw(|frame| self.draw(frame))?;
            if !event::poll(FRAME)? {
                continue;
            }
            // Windows also reports when a key is let go.
            let Event::Key(key) = event::read()? else {
                continue;
            };
            if key.kind == KeyEventKind::Release {
                continue;
            }
            if self.start.elapsed() < INTRO {
                self.start -= INTRO;
                continue;
            }
            match self.key(key) {
                Next::Stay => {}
                Next::Quit => return Ok(()),
                Next::Leave(outside) => {
                    ratatui::restore();
                    let result = match outside {
                        Outside::Login => icloud::profiles().and_then(|profiles| {
                            auth::run(auth::Command::Login, &profiles, &[], false)
                        }),
                        Outside::Install(product, version) => software::run(
                            &Client::new(),
                            software::Options::new(product, version),
                            false,
                        ),
                    };
                    match &result {
                        Ok(()) => self.log("done".into()),
                        Err(err) => {
                            eprintln!("error: {err}");
                            self.log(format!("error: {err}"));
                        }
                    }
                    println!("\nPress Enter to return to appled.");
                    io::stdin().read_line(&mut String::new())?;
                    *terminal = ratatui::init();
                    self.load_icloud();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};

    use std::time::Instant;

    use appled::ipsw::Device;
    use ratatui::crossterm::event::{KeyCode, KeyEvent};

    use super::{
        app::{Message, TABS},
        *,
    };
    use crate::software::Product;

    fn app() -> App {
        let mut app = App::new(mpsc::channel().0);
        app.start -= INTRO;
        app.receive(Message::Catalog(Ok(["iPhone14,2", "iPad13,1"]
            .map(|identifier| Device {
                name: format!("Model {identifier}"),
                identifier: identifier.into(),
                boards: Vec::new(),
            })
            .into())));
        app
    }

    fn press(app: &mut App, code: KeyCode) -> Next {
        app.key(KeyEvent::from(code))
    }

    fn screen(app: &mut App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        terminal.backend().to_string()
    }

    #[test]
    fn draws_every_tab_at_any_size() {
        let mut app = app();
        for (index, (_, name)) in TABS.iter().enumerate() {
            press(&mut app, KeyCode::Char((b'1' + index as u8) as char));
            assert!(screen(&mut app, 100, 30).contains(name));
            screen(&mut app, 20, 5);
            screen(&mut app, 1, 1);
        }
        app.start = Instant::now();
        screen(&mut app, 100, 30);
        screen(&mut app, 1, 1);
    }

    #[test]
    fn searches_models_including_letters_that_are_shortcuts() {
        let mut app = app();
        press(&mut app, KeyCode::Char('3'));
        press(&mut app, KeyCode::Char('/'));
        for c in "ipad13".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        assert_eq!(app.models.rows, [["Model iPad13,1", "iPad13,1"]]);
        press(&mut app, KeyCode::Char('q'));
        assert!(app.models.rows.is_empty());
    }

    #[test]
    fn filter_applies_to_the_models() {
        let mut app = app();
        press(&mut app, KeyCode::Char('f'));
        assert_eq!(app.models.rows, [["Model iPhone14,2", "iPhone14,2"]]);
        assert!(screen(&mut app, 100, 30).contains("/ iPhone"));
        press(&mut app, KeyCode::Char('F'));
        assert_eq!(app.models.rows.len(), 2);
    }

    #[test]
    fn lists_are_grouped() {
        let mut app = app();
        press(&mut app, KeyCode::Char('3'));
        let headings: Vec<_> = app.models.headings.iter().map(|h| h.1.as_str()).collect();
        assert_eq!(headings, ["iPhone", "iPad"]);
        // Arrows change the category here, but not on a tab without categories.
        press(&mut app, KeyCode::Right);
        assert_eq!(app.filter, 1);
        press(&mut app, KeyCode::Char('5'));
        press(&mut app, KeyCode::Right);
        assert_eq!(app.filter, 1);
        assert!(screen(&mut app, 120, 40).contains("Dopamine"));
        assert_eq!(app.jailbreak.rows.len(), app.jailbreak_tools.len());
    }

    #[test]
    fn install_starts_what_is_selected() {
        let mut app = app();
        app.receive(Message::Itunes(Ok(vec![
            ["iTunes", "12.9", "2018-09-25", ""]
                .map(str::to_owned)
                .to_vec(),
        ])));
        press(&mut app, KeyCode::Char('6'));
        press(&mut app, KeyCode::End);
        let next = press(&mut app, KeyCode::Enter);
        assert!(matches!(
            next,
            Next::Leave(Outside::Install(Product::Itunes, Some(version))) if version == "12.9"
        ));
    }
}
