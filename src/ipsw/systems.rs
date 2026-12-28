//! Works out which systems a release is for. ipsw.me files the over-the-air
//! updates of iPhone, iPad, Apple TV and HomePod all under `iOS OTA`.

use std::collections::HashMap;

use super::ReleaseDay;
use crate::family::Os;

const MIXED: &str = "iOS OTA";

/// Fills in [`Release::systems`](super::Release::systems).
pub fn fill_in(days: &mut [ReleaseDay]) {
    // The same build number in a properly filed release tells the system.
    let mut builds: HashMap<String, Vec<Os>> = HashMap::new();
    for release in days.iter().flat_map(|day| &day.releases) {
        if let (Some(os), Some(build)) = (parse(&release.kind), release.build()) {
            let known = builds.entry(build.to_owned()).or_default();
            // Macs number their builds independently, so a match means nothing.
            if os != Os::MacOs && !known.contains(&os) {
                known.push(os);
            }
        }
    }
    for release in days.iter_mut().flat_map(|day| &mut day.releases) {
        release.systems = if release.kind == MIXED {
            release
                .build()
                .map_or_else(Vec::new, |build| match builds.get(build) {
                    Some(known) if !known.is_empty() => known.clone(),
                    _ => guess(build),
                })
        } else {
            parse(&release.kind).into_iter().collect()
        };
        release.systems.sort_by_key(|os| *os as u8);
    }
}

fn parse(kind: &str) -> Option<Os> {
    Some(match kind {
        "iOS" | "iPhoneOS" => Os::Ios,
        "iPadOS" => Os::IpadOs,
        "macOS" => Os::MacOs,
        "tvOS" => Os::TvOs,
        "audioOS" => Os::AudioOs,
        "HomeView software" => Os::HomeView,
        "watchOS" => Os::WatchOs,
        "visionOS" => Os::VisionOs,
        "bridgeOS" => Os::BridgeOs,
        _ => return None,
    })
}

/// Build numbers such as `18J411`: Apple uses the letters up to H for iPhone and
/// iPad, and later ones for Apple TV.
fn guess(build: &str) -> Vec<Os> {
    let digits = build.bytes().take_while(u8::is_ascii_digit).count();
    let generation: u32 = build[..digits].parse().unwrap_or(0);
    match build.as_bytes().get(digits) {
        // 17 is version 13, the first iPadOS
        Some(b'A'..=b'H') if generation >= 17 => vec![Os::Ios, Os::IpadOs],
        Some(b'A'..=b'H') => vec![Os::Ios],
        Some(b'J'..=b'Y') => vec![Os::TvOs],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipsw::Release;

    #[test]
    fn sorts_out_mixed_updates() {
        let release = |kind: &str, name: &str| Release {
            name: name.into(),
            date: String::new(),
            count: 1,
            kind: kind.into(),
            systems: Vec::new(),
        };
        let mut days = [ReleaseDay {
            date: String::new(),
            releases: vec![
                release("iPadOS", "iPadOS 26.7.5 (23H250)"),
                release("macOS", "macOS 26.7.5 (23H250)"),
                release(MIXED, "iOS OTA 9.9.26.7.5 (23H250)"),
                release(MIXED, "iOS OTA 14.0.2 (18J411)"),
                release(MIXED, "iOS OTA 9.9.11.1 (15B92)"),
                release("iTunes", "iTunes 12.9"),
            ],
        }];
        fill_in(&mut days);
        let releases = &days[0].releases;
        assert_eq!(releases[2].systems, [Os::IpadOs]);
        assert_eq!(releases[2].label(), "iPadOS 26.7.5 (23H250) OTA");
        assert_eq!(releases[3].label(), "tvOS 14.0.2 (18J411) OTA");
        assert_eq!(releases[4].systems, [Os::Ios]);
        assert!(releases[5].systems.is_empty());
        assert_eq!(releases[5].label(), "iTunes 12.9");
    }
}
