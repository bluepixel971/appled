use std::io::{self, IsTerminal};

use appled::icloud::{Error, Profile, Profiles, Session, SignIn, TwoFactor};
use clap::Subcommand;
use serde::Serialize;

use super::icloud::choose;
use crate::{
    Result,
    output::{print_json, print_table, printable, prompt},
    platform,
};

const CODE_ATTEMPTS: usize = 3;
pub const REGISTER_PAGE: &str = "https://account.apple.com/account";
const SANDBOX_PAGE: &str = "https://appstoreconnect.apple.com/access/users/sandbox";

#[derive(Subcommand)]
pub enum Command {
    /// Sign in with an Apple Account; repeat to add more accounts
    Login,
    /// Create an Apple Account on Apple's website, then sign in here
    Register {
        /// Create a test account for app development instead
        #[arg(long)]
        sandbox: bool,
    },
    /// Check with Apple whether the profiles are still signed in
    Status,
    /// List the signed-in accounts
    Profiles,
    /// Choose the profile to use when --profile is not given
    Use {
        /// Profile number or account
        #[arg(value_name = "PROFILE")]
        chosen: String,
    },
    /// Renew the sign-in without entering the password (all profiles by default)
    Refresh,
    /// Sign out and delete the saved sign-in (active profile by default)
    #[command(visible_alias = "logout")]
    Disconnect,
}

pub fn run(command: Command, profiles: &Profiles, selected: &[String], json: bool) -> Result<()> {
    if !selected.is_empty()
        && matches!(
            command,
            Command::Login | Command::Register { .. } | Command::Profiles | Command::Use { .. }
        )
    {
        return Err("--profile does not apply to this command".into());
    }
    let everything = ["all".to_owned()];
    let or_all = if selected.is_empty() {
        &everything
    } else {
        selected
    };
    match command {
        Command::Login => login(profiles),
        Command::Register { sandbox } => register(profiles, sandbox),
        Command::Status => check(profiles, or_all, json),
        Command::Profiles => list(&profiles.list()?, json),
        Command::Use { chosen } => {
            let chosen = choose(profiles, &[chosen])?;
            let [profile] = &chosen[..] else {
                return Err("choose a single profile".into());
            };
            profiles.activate(profile.number)?;
            println!("Now using {}.", describe(profile));
            Ok(())
        }
        Command::Refresh => check(profiles, or_all, json),
        Command::Disconnect => disconnect(profiles, selected),
    }
}

fn login(profiles: &Profiles) -> Result<()> {
    if !io::stdin().is_terminal() {
        return Err("signing in asks for your password, so it needs a terminal".into());
    }
    println!("Your password is used once to sign in at Apple. It is not saved.");
    let account = prompt("Apple Account (email or phone): ")?;
    if account.is_empty() {
        return Err("no Apple Account entered".into());
    }
    let password = rpassword::prompt_password("Password (hidden): ")?;
    let number = profiles.number_for(&account)?;
    let session = match Session::sign_in(&profiles.file(number), &account, &password)? {
        SignIn::Done(session) => session,
        SignIn::NeedsCode(two_factor) => verify(two_factor)?,
    };
    profiles.activate(number)?;
    println!(
        "Signed in as {} (profile {number}, now active). Try `appled icloud devices`.",
        session.account()
    );
    Ok(())
}

fn verify(mut two_factor: TwoFactor) -> Result<Session> {
    let can_text = !two_factor.phones().is_empty();
    println!(
        "\nApple needs a verification code. {}",
        if two_factor.pushed() {
            "Tap Allow on one of your Apple devices to see it."
        } else {
            "Apple could not show one on your devices."
        }
    );
    let question = if can_text {
        "6-digit code (\"again\" to resend, \"sms\" for a text message): "
    } else {
        "6-digit code (\"again\" to resend): "
    };
    let mut attempts = 0;
    while attempts < CODE_ATTEMPTS {
        let answer = prompt(question)?;
        if can_text && answer.eq_ignore_ascii_case("sms") {
            let phone = choose_phone(&two_factor)?;
            let phone = two_factor.phones()[phone].clone();
            two_factor.send_text(&phone)?;
            println!("Sent a code to {}.", printable(&phone.number));
            continue;
        }
        if answer.eq_ignore_ascii_case("again") {
            match two_factor.push() {
                Ok(()) => println!("Sent again to your Apple devices."),
                Err(err) => println!("Apple did not send it: {err}"),
            }
            continue;
        }
        let Some(code) = code(&answer) else {
            println!("The code has 6 digits.");
            continue;
        };
        attempts += 1;
        match two_factor.submit(&code) {
            Ok(()) => return Ok(two_factor.finish()?),
            Err(err @ Error::WrongCode) if attempts < CODE_ATTEMPTS => println!("{err}."),
            Err(err) => return Err(err.into()),
        }
    }
    Err(Error::WrongCode.into())
}

/// Apple shows codes with a space in the middle.
pub fn code(answer: &str) -> Option<String> {
    let code: String = answer.chars().filter(|c| !c.is_whitespace()).collect();
    (code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit())).then_some(code)
}

/// Deletes the saved sign-in. Returns whether Apple confirmed the end of it.
pub fn sign_out(profiles: &Profiles, number: u32) -> Result<bool> {
    let file = profiles.file(number);
    Ok(match Session::load(&file) {
        Ok(session) => session.sign_out()?,
        Err(_) => {
            Session::forget(&file)?;
            false
        }
    })
}

fn choose_phone(two_factor: &TwoFactor) -> Result<usize> {
    let phones = two_factor.phones();
    if phones.len() == 1 {
        return Ok(0);
    }
    for (index, phone) in phones.iter().enumerate() {
        println!("  {}) {}", index + 1, printable(&phone.number));
    }
    loop {
        if let Ok(number) = prompt("Which number? ")?.parse::<usize>()
            && (1..=phones.len()).contains(&number)
        {
            return Ok(number - 1);
        }
    }
}

/// Apple only creates accounts on its website, so this covers the way there and back.
fn register(profiles: &Profiles, sandbox: bool) -> Result<()> {
    let page = if sandbox {
        println!(
            "Sandbox accounts are Apple's test accounts for in-app purchases. They need a\n\
             developer membership, and sign in on test devices rather than to iCloud."
        );
        SANDBOX_PAGE
    } else {
        println!("Apple creates accounts on its own website, to check your email and phone.");
        REGISTER_PAGE
    };
    match platform::open_url(page) {
        Ok(()) => println!("Opening {page}"),
        Err(_) => println!("Open this page in your browser: {page}"),
    }
    if sandbox || !io::stdin().is_terminal() {
        return Ok(());
    }
    prompt("\nPress Enter when your account is ready, to sign in here (Ctrl+C to stop): ")?;
    login(profiles)
}

/// Renews each sign-in. That is also the only sure way to tell whether Apple
/// still accepts it, so `status` and `refresh` do the same.
fn check(profiles: &Profiles, selected: &[String], json: bool) -> Result<()> {
    #[derive(Serialize)]
    struct Output {
        profile: u32,
        account: Option<String>,
        active: bool,
        signed_in: bool,
        error: Option<String>,
    }

    let results: Vec<Output> = choose(profiles, selected)?
        .into_iter()
        .map(|profile| {
            let result = Session::load(&profiles.file(profile.number))
                .and_then(|mut session| session.refresh());
            Output {
                profile: profile.number,
                account: profile.account,
                active: profile.active,
                signed_in: result.is_ok(),
                error: result.err().map(|err| match err {
                    Error::SignInRequired => "expired; sign in again".to_owned(),
                    err => err.to_string(),
                }),
            }
        })
        .collect();
    let failed = results.iter().filter(|result| !result.signed_in).count();
    if json {
        print_json(&results)?;
    } else {
        print_table(
            ["PROFILE", "ACCOUNT", "ACTIVE", "STATUS"],
            results.into_iter().map(|result| {
                [
                    result.profile.to_string(),
                    result.account.unwrap_or_else(|| "-".into()),
                    if result.active { "yes" } else { "" }.into(),
                    result.error.unwrap_or_else(|| "signed in".into()),
                ]
            }),
        )?;
    }
    if failed > 0 {
        return Err(format!("{failed} profile(s) are not signed in").into());
    }
    Ok(())
}

fn list(profiles: &[Profile], json: bool) -> Result<()> {
    #[derive(Serialize)]
    struct Output<'a> {
        profile: u32,
        account: Option<&'a str>,
        active: bool,
    }

    if json {
        let output: Vec<_> = profiles
            .iter()
            .map(|profile| Output {
                profile: profile.number,
                account: profile.account.as_deref(),
                active: profile.active,
            })
            .collect();
        return print_json(&output);
    }
    if profiles.is_empty() {
        println!("No profiles yet. Add one with `appled icloud auth login`.");
        return Ok(());
    }
    print_table(
        ["PROFILE", "ACCOUNT", "ACTIVE"],
        profiles.iter().map(|profile| {
            [
                profile.number.to_string(),
                profile
                    .account
                    .clone()
                    .unwrap_or_else(|| "(damaged; disconnect it and sign in again)".into()),
                if profile.active { "yes" } else { "" }.into(),
            ]
        }),
    )
}

fn disconnect(profiles: &Profiles, selected: &[String]) -> Result<()> {
    for profile in choose(profiles, selected)? {
        let confirmed = sign_out(profiles, profile.number)?;
        println!("Disconnected {}.", describe(&profile));
        if !confirmed {
            println!("  Apple did not confirm it; you can check at https://account.apple.com");
        }
    }
    if let Some(active) = profiles.list()?.iter().find(|profile| profile.active) {
        println!("Active now: {}.", describe(active));
    }
    Ok(())
}

pub fn describe(profile: &Profile) -> String {
    let account = profile.account.as_deref().unwrap_or("unknown account");
    printable(&format!("profile {} ({account})", profile.number))
}
