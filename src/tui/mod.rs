//! The full-screen interface. Slow work runs in threads that report back over a
//! channel, so the screen always reacts to keys.

mod app;
mod keys;
mod list;
mod lists;
mod mouse;
mod rows;
mod sign_in;
mod theme;
mod view;
mod work;

use std::{
    io, panic,
    sync::mpsc::{self, Receiver},
    time::Duration,
};

use appled::ipsw::Client;
use ratatui::{
    DefaultTerminal,
    crossterm::{
        event::{
            self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind, MouseEventKind,
        },
        execute,
    },
};

use crate::{Result, settings::Settings, software};
use app::{App, INTRO, Message, Next, Outside};

const FRAME: Duration = Duration::from_millis(80);

pub fn run() -> Result<()> {
    let (sender, receiver) = mpsc::channel();
    let mut app = App::new(sender, Settings::load());
    app.update_appled();
    app.watch_devices();
    app.load_icloud();
    app.load_catalog();
    app.watch_releases();
    app.load_itunes();
    app.load_installed();

    // A crash would otherwise leave the terminal sending mouse events.
    let hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let _ = execute!(io::stdout(), DisableMouseCapture);
        hook(info);
    }));
    let mut terminal = open();
    let result = app.main_loop(&mut terminal, &receiver);
    close();
    result
}

fn open() -> DefaultTerminal {
    let terminal = ratatui::init();
    // Everything also works without a mouse.
    let _ = execute!(io::stdout(), EnableMouseCapture);
    terminal
}

fn close() {
    let _ = execute!(io::stdout(), DisableMouseCapture);
    ratatui::restore();
}

impl App {
    fn event(&mut self, event: &Event) -> Next {
        // Windows also reports when a key is let go.
        let pressed = match event {
            Event::Key(key) => key.kind != KeyEventKind::Release,
            Event::Mouse(mouse) => matches!(mouse.kind, MouseEventKind::Down(_)),
            _ => false,
        };
        if pressed && self.start.elapsed() < INTRO {
            self.start -= INTRO;
            return Next::Stay;
        }
        match event {
            Event::Key(key) if pressed => self.key(*key),
            Event::Mouse(mouse) => self.mouse(*mouse),
            _ => Next::Stay,
        }
    }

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
            // Moving the mouse sends many events; drawing after each would lag.
            let mut next = self.event(&event::read()?);
            while matches!(next, Next::Stay) && event::poll(Duration::ZERO)? {
                next = self.event(&event::read()?);
            }
            match next {
                Next::Stay => {}
                Next::Quit => return Ok(()),
                Next::Leave(outside) => {
                    close();
                    let result = match outside {
                        Outside::Install(product, version) => software::run(
                            &Client::new(),
                            software::Options::new(product, version),
                            false,
                        ),
                        Outside::Remove(product) => {
                            software::remove::run(&software::remove::Options::new(product), false)
                        }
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
                    *terminal = open();
                    self.load_icloud();
                    self.load_installed();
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
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent};

    use super::{
        app::{Message, TABS},
        *,
    };
    use crate::{devices::Event, software::Product};

    fn app() -> App {
        let mut app = App::new(mpsc::channel().0, Settings::default());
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
        assert_eq!(
            app.models.rows,
            [["Model iPad13,1", "available", "14.0 to 17.3.1", "iPad13,1"]]
        );
        press(&mut app, KeyCode::Char('q'));
        assert!(app.models.rows.is_empty());
    }

    #[test]
    fn filter_applies_to_the_models() {
        let mut app = app();
        press(&mut app, KeyCode::Char('f'));
        assert_eq!(app.models.rows.len(), 1);
        assert_eq!(app.models.rows[0][3], "iPhone14,2");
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
        press(&mut app, KeyCode::Char('6'));
        press(&mut app, KeyCode::Right);
        assert_eq!(app.filter, 1);
    }

    #[test]
    fn lists_every_jailbreak_by_kind_of_device() {
        let mut app = app();
        press(&mut app, KeyCode::Char('5'));
        assert!(screen(&mut app, 120, 40).contains("Dopamine"));
        assert_eq!(app.jailbreak.rows.len(), app.jailbreak_tools.len());
        let all = app.jailbreak.rows.len();
        press(&mut app, KeyCode::Right);
        assert!((1..all).contains(&app.jailbreak.rows.len()));
        assert_eq!(app.jailbreak.rows.len(), app.jailbreak_tools.len());
    }

    fn click(app: &mut App, column: u16, row: u16) -> Next {
        app.event(&event::Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }))
    }

    /// Where a text is on the screen
    fn find(screen: &str, text: &str) -> (u16, u16) {
        screen
            .lines()
            .enumerate()
            .find_map(|(row, line)| {
                let at = line.find(text)?;
                // The first character is a quote.
                Some((line[..at].chars().count() as u16 - 1, row as u16))
            })
            .unwrap_or_else(|| panic!("no {text:?} in\n{screen}"))
    }

    #[test]
    fn the_mouse_hits_what_is_shown() {
        let mut app = app();
        let shown = screen(&mut app, 120, 40);
        let (x, y) = find(&shown, "3:UPDATES");
        click(&mut app, x, y);
        assert!(app.tab == app::Tab::Updates);

        let shown = screen(&mut app, 120, 40);
        let (x, y) = find(&shown, "Model iPad13,1");
        click(&mut app, x, y);
        assert_eq!(app.models.state.selected(), Some(1));
        // Clicking twice opens it.
        click(&mut app, x, y);
        assert_eq!(app.device.as_ref().unwrap().identifier, "iPad13,1");

        app.device = None;
        let (x, y) = find(&screen(&mut app, 120, 40), " iPad   ");
        click(&mut app, x, y);
        assert_eq!(app::FILTERS[app.filter].0, "iPad");
    }

    #[test]
    fn the_mouse_hits_rows_of_a_scrolled_list() {
        let mut app = app();
        press(&mut app, KeyCode::Char('5'));
        screen(&mut app, 120, 30);
        press(&mut app, KeyCode::End);
        screen(&mut app, 120, 30);
        for _ in 0..12 {
            press(&mut app, KeyCode::Up);
        }
        let shown = screen(&mut app, 120, 30);
        assert!(app.jailbreak.state.offset() > 0);
        let places: Vec<_> = app.places.rows.iter().map(|(p, row)| (p.y, *row)).collect();
        assert!(places.len() > 5);
        for (y, row) in places {
            let line = shown.lines().nth(usize::from(y)).unwrap();
            assert!(line.contains(&app.jailbreak.rows[row][0]), "{row}: {line}");
        }
    }

    #[test]
    fn signs_in_without_showing_the_password() {
        let mut app = app();
        press(&mut app, KeyCode::Char('2'));
        press(&mut app, KeyCode::Char('a'));
        for c in "q@example.com".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        press(&mut app, KeyCode::Enter);
        for c in "sesame".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        let shown = screen(&mut app, 100, 30);
        assert!(shown.contains("q@example.com") && shown.contains("••••••_"));
        assert!(!shown.contains("sesame"));
        press(&mut app, KeyCode::Esc);
        assert!(app.sign_in.is_none());
    }

    #[test]
    fn events_show_for_a_moment() {
        let mut app = app();
        let event = Event::Connected("Test (iPhone 16) on USB".into());
        app.receive(Message::Scan(Vec::new(), vec![event]));
        assert_eq!(app.toasts.len(), 1);
        assert!(screen(&mut app, 100, 30).contains("Connected"));
        app.toasts[0].since -= Duration::from_secs(60);
        screen(&mut app, 100, 30);
        assert!(app.toasts.is_empty());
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
