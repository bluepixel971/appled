//! Every known jailbreak with the devices and versions it works on, from AppleDB.
//! `scripts/update-jailbreaks.py` renews the data.

use std::{fmt, sync::LazyLock};

use serde::Deserialize;

static DATA: LazyLock<Data> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/jailbreaks.json")).expect("a test reads this file")
});

#[derive(Deserialize)]
struct Data {
    checked: String,
    tools: Vec<Tool>,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
pub struct Tool {
    pub name: String,
    pub site: String,
    /// E.g. `semi-untethered`
    pub kind: String,
    support: Vec<Support>,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
struct Support {
    devices: Vec<String>,
    versions: Vec<Range>,
}

/// First and last version. Without a last one, later versions work as well.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Range(String, Option<String>);

impl Range {
    fn contains(&self, version: &str) -> bool {
        let version = parts(version);
        parts(&self.0) <= version && self.1.as_ref().is_none_or(|last| version <= parts(last))
    }

    /// Without a last version, this is above every version.
    fn end(&self) -> [u32; 4] {
        self.1.as_deref().map_or([u32::MAX; 4], parts)
    }
}

impl fmt::Display for Range {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.1 {
            Some(last) if *last == self.0 => f.write_str(last),
            Some(last) => write!(f, "{} to {last}", self.0),
            None => write!(f, "{} and later", self.0),
        }
    }
}

/// Whether a device can be jailbroken
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    Available,
    Unavailable,
    /// Only on some versions, and the version is not known
    DependsOnVersion,
}

impl fmt::Display for Availability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Available => "available",
            Self::Unavailable => "unavailable",
            Self::DependsOnVersion => "some versions",
        })
    }
}

/// All jailbreaks, those for the newest versions first
pub fn tools() -> &'static [Tool] {
    &DATA.tools
}

/// The day the data is from
pub fn checked() -> &'static str {
    &DATA.checked
}

/// None for devices that jailbreaks are not about, such as a Mac.
pub fn availability(identifier: &str, version: Option<&str>) -> Option<Availability> {
    const KINDS: [&str; 7] = [
        "iPhone",
        "iPad",
        "iPod",
        "AppleTV",
        "Watch",
        "AudioAccessory",
        "RealityDevice",
    ];
    if !KINDS.iter().any(|kind| identifier.starts_with(kind)) {
        return None;
    }
    Some(match version {
        _ if tools().iter().all(|tool| !tool.knows(identifier)) => Availability::Unavailable,
        None => Availability::DependsOnVersion,
        Some(version) if tools_for(identifier, version).next().is_some() => Availability::Available,
        Some(_) => Availability::Unavailable,
    })
}

pub fn tools_for<'a>(
    identifier: &'a str,
    version: &'a str,
) -> impl Iterator<Item = &'static Tool> + 'a {
    tools().iter().filter(move |tool| {
        tool.ranges(|device| device == identifier)
            .any(|range| range.contains(version))
    })
}

/// The versions of a device that have a jailbreak, from the first to the last.
/// Some in between may have none.
pub fn versions(identifier: &str) -> Option<Range> {
    span(
        tools()
            .iter()
            .flat_map(|tool| tool.ranges(|device| device == identifier)),
    )
}

impl Tool {
    fn knows(&self, identifier: &str) -> bool {
        self.ranges(|device| device == identifier).next().is_some()
    }

    fn ranges(&self, wanted: impl Fn(&str) -> bool) -> impl Iterator<Item = &Range> {
        self.support
            .iter()
            .filter(move |support| support.devices.iter().any(|device| wanted(device)))
            .flat_map(|support| &support.versions)
    }

    /// The number of wanted devices this works on, and on which versions
    pub fn covers(&self, wanted: impl Fn(&str) -> bool) -> Option<(usize, Range)> {
        let devices = self.support.iter().flat_map(|support| &support.devices);
        let count = devices.filter(|device| wanted(device)).count();
        span(self.ranges(&wanted)).map(|range| (count, range))
    }
}

fn span<'a>(ranges: impl Iterator<Item = &'a Range>) -> Option<Range> {
    ranges.fold(None, |span: Option<Range>, range| {
        let Some(mut span) = span else {
            return Some(range.clone());
        };
        if parts(&range.0) < parts(&span.0) {
            span.0.clone_from(&range.0);
        }
        if range.end() > span.end() {
            span.1.clone_from(&range.1);
        }
        Some(span)
    })
}

fn parts(version: &str) -> [u32; 4] {
    let mut numbers = version.split('.').map(|part| part.parse().unwrap_or(0));
    std::array::from_fn(|_| numbers.next().unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_tools_for_a_device() {
        for (identifier, version, expected) in [
            ("iPhone17,3", "27.2.1", vec![]),
            ("iPhone12,1", "18.7.1", vec!["Dopamine"]),
            ("iPhone12,1", "18.7.2", vec![]),
            ("iPhone12,1", "26.0.1", vec!["Dopamine"]),
            ("iPhone12,1", "26.1", vec![]),
            ("iPhone14,2", "17.3.1", vec!["Dopamine"]),
            ("iPhone14,2", "17.4", vec![]),
            ("iPhone10,3", "16.7.12", vec!["palera1n", "Dopamine"]),
            ("iPad7,11", "18.7.13", vec!["palera1n"]),
            ("AppleTV6,2", "18.2", vec!["palera1n"]),
            ("AppleTV14,1", "26.5", vec![]),
            ("AudioAccessory1,1", "14.4", vec!["checkra1n"]),
            ("Watch3,1", "4.1", vec!["jelbrekTime"]),
        ] {
            let found: Vec<_> = tools_for(identifier, version)
                .map(|tool| tool.name.as_str())
                .collect();
            assert_eq!(found, expected, "{identifier} {version}");
        }
        assert!(tools_for("iPhone6,1", "12.5.7").any(|tool| tool.name == "checkra1n"));
        assert!(tools_for("iPhone1,1", "1.1.4").any(|tool| tool.name == "ZiPhone"));
    }

    #[test]
    fn tells_whether_a_device_can_be_jailbroken() {
        use Availability::*;
        for (identifier, version, expected) in [
            ("iPhone12,1", None, Some(DependsOnVersion)),
            ("iPhone12,1", Some("18.7.1"), Some(Available)),
            ("iPhone12,1", Some("27.2.1"), Some(Unavailable)),
            // No tool exists, so the version does not matter.
            ("iPhone17,3", None, Some(Unavailable)),
            ("AudioAccessory5,1", None, Some(Unavailable)),
            ("Mac16,1", Some("27.1"), None),
        ] {
            assert_eq!(availability(identifier, version), expected, "{identifier}");
        }
    }

    #[test]
    fn sums_up_versions() {
        let versions = |identifier| super::versions(identifier).map(|range| range.to_string());
        assert_eq!(versions("iPhone12,1").unwrap(), "13.0 to 26.0.1");
        assert!(versions("iPhone10,3").unwrap().ends_with(" and later"));
        assert_eq!(versions("iPhone17,3"), None);
    }

    #[test]
    fn the_data_is_sound() {
        assert!(tools().len() > 100 && checked().len() == 10);
        for tool in tools() {
            assert!(tool.site.starts_with("http"), "{}", tool.name);
            for range in tool.support.iter().flat_map(|support| &support.versions) {
                assert!(parts(&range.0) <= range.end(), "{}", tool.name);
            }
        }
    }
}
