//! Signing in to iCloud without leaving the interface.

use std::fmt;

use appled::icloud::{Error, Session, SignIn, TwoFactor};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::app::{App, Message, Tab};
use crate::{
    Result,
    cli::{auth, icloud},
    output::printable,
};

/// What the user has entered so far. The password is dropped once it is used.
pub(super) struct Form {
    pub(super) account: String,
    pub(super) password: String,
    pub(super) code: String,
    pub(super) step: Step,
    pub(super) note: String,
    /// The phone that gets the next text message
    next_phone: usize,
}

pub(super) enum Step {
    Account,
    Password,
    /// Apple is being asked
    Waiting,
    Code(Box<Challenge>),
}

pub(super) struct Challenge {
    two_factor: TwoFactor,
    profile: u32,
}

/// What came of asking Apple
pub(super) enum Answer {
    NeedsCode(Box<Challenge>, String),
    /// The account
    Done(String),
    Failed(String),
}

impl Form {
    fn new(note: &str) -> Self {
        Self {
            account: String::new(),
            password: String::new(),
            code: String::new(),
            step: Step::Account,
            note: note.to_owned(),
            next_phone: 0,
        }
    }

    fn field(&mut self) -> Option<&mut String> {
        match self.step {
            Step::Account => Some(&mut self.account),
            Step::Password => Some(&mut self.password),
            Step::Code(_) => Some(&mut self.code),
            Step::Waiting => None,
        }
    }
}

impl fmt::Debug for Form {
    /// Leaves out the secrets.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Form").finish_non_exhaustive()
    }
}

impl App {
    pub(super) fn open_sign_in(&mut self, note: &str) {
        self.tab = Tab::Icloud;
        self.sign_in = Some(Form::new(note));
    }

    pub(super) fn sign_in_key(&mut self, key: KeyEvent) {
        let Some(form) = &mut self.sign_in else {
            return;
        };
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        match (key.code, &form.step) {
            // The answer could no longer be shown, so it has to arrive first.
            (_, Step::Waiting) => {}
            (KeyCode::Esc, _) => {
                self.sign_in = None;
                self.log("sign-in cancelled".into());
            }
            (KeyCode::Up | KeyCode::BackTab, Step::Password) => form.step = Step::Account,
            (KeyCode::Enter | KeyCode::Down | KeyCode::Tab, Step::Account) => {
                form.account = form.account.trim().to_owned();
                if !form.account.is_empty() {
                    form.step = Step::Password;
                }
            }
            (KeyCode::Enter, Step::Password) if !form.password.is_empty() => {
                let account = form.account.clone();
                let password = std::mem::take(&mut form.password);
                self.ask_apple("signing in...", move || start(&account, &password));
            }
            (KeyCode::Enter, Step::Code(_)) => match auth::code(&form.code) {
                Some(code) => self.answer_challenge("checking the code...", move |challenge| {
                    submit(challenge, &code)
                }),
                None => form.note = "the code has 6 digits".into(),
            },
            (KeyCode::Char('r'), Step::Code(_)) if control => {
                self.answer_challenge("asking Apple to send it again...", |mut challenge| {
                    let note = match challenge.two_factor.push() {
                        Ok(()) => "sent again to your Apple devices".to_owned(),
                        Err(err) => format!("Apple did not send it: {err}"),
                    };
                    Ok(Answer::NeedsCode(challenge, note))
                });
            }
            (KeyCode::Tab, Step::Code(_)) => {
                let next = form.next_phone;
                form.next_phone += 1;
                self.answer_challenge("asking for a text message...", move |challenge| {
                    Ok(text(challenge, next))
                });
            }
            (KeyCode::Backspace, _) => {
                form.field().map(String::pop);
            }
            (KeyCode::Char(c), _) if !control => {
                if let Some(field) = form.field() {
                    field.push(c);
                }
            }
            _ => {}
        }
    }

    pub(super) fn sign_in_answer(&mut self, answer: Answer) {
        let Some(form) = &mut self.sign_in else {
            return;
        };
        match answer {
            Answer::NeedsCode(challenge, note) => {
                form.code.clear();
                form.note = note;
                form.step = Step::Code(challenge);
            }
            Answer::Done(account) => {
                self.sign_in = None;
                self.log(format!("signed in as {account}"));
                self.tell("Signed in to iCloud", &account);
                self.load_icloud();
            }
            Answer::Failed(err) => {
                form.note = err;
                form.step = Step::Password;
            }
        }
    }

    fn answer_challenge(
        &mut self,
        note: &str,
        work: impl FnOnce(Box<Challenge>) -> Result<Answer> + Send + 'static,
    ) {
        let step = self
            .sign_in
            .as_mut()
            .map(|form| std::mem::replace(&mut form.step, Step::Waiting));
        if let Some(Step::Code(challenge)) = step {
            self.ask_apple(note, move || work(challenge));
        }
    }

    fn ask_apple(&mut self, note: &str, work: impl FnOnce() -> Result<Answer> + Send + 'static) {
        if let Some(form) = &mut self.sign_in {
            form.step = Step::Waiting;
            form.note = note.to_owned();
        }
        self.spawn(move |_| {
            Message::SignIn(work().unwrap_or_else(|err| Answer::Failed(err.to_string())))
        });
    }
}

fn start(account: &str, password: &str) -> Result<Answer> {
    let profiles = icloud::profiles()?;
    let profile = profiles.number_for(account)?;
    match Session::sign_in(&profiles.file(profile), account, password)? {
        SignIn::Done(session) => done(&session, profile),
        SignIn::NeedsCode(two_factor) => {
            let note = if two_factor.pushed() {
                "tap Allow on one of your Apple devices to see the code"
            } else {
                "Apple could not show a code on your devices; press Tab for a text message"
            };
            let challenge = Challenge {
                two_factor,
                profile,
            };
            Ok(Answer::NeedsCode(Box::new(challenge), note.into()))
        }
    }
}

fn submit(mut challenge: Box<Challenge>, code: &str) -> Result<Answer> {
    match challenge.two_factor.submit(code) {
        Ok(()) => done(&challenge.two_factor.finish()?, challenge.profile),
        Err(err @ Error::WrongCode) => Ok(Answer::NeedsCode(challenge, err.to_string())),
        Err(err) => Err(err.into()),
    }
}

fn text(mut challenge: Box<Challenge>, next: usize) -> Answer {
    let phones = challenge.two_factor.phones();
    let phone = next
        .checked_rem(phones.len())
        .and_then(|index| phones.get(index))
        .cloned();
    let note = match phone {
        None => "Apple lists no phone number for this account".to_owned(),
        Some(phone) => match challenge.two_factor.send_text(&phone) {
            Ok(()) => format!("sent a code to {}", printable(&phone.number)),
            Err(err) => format!("Apple did not send it: {err}"),
        },
    };
    Answer::NeedsCode(challenge, note)
}

fn done(session: &Session, profile: u32) -> Result<Answer> {
    icloud::profiles()?.activate(profile)?;
    Ok(Answer::Done(session.account().to_owned()))
}
