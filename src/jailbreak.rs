//! Which jailbreak supports which chip and version. The ranges are those the projects
//! publish, as of 28 December 2026; `web/lib/jailbreak.ts` has the same.

#[derive(Debug, PartialEq, Eq)]
pub struct Tool {
    pub name: &'static str,
    pub site: &'static str,
    pub about: &'static str,
}

pub static DOPAMINE: Tool = Tool {
    name: "Dopamine",
    site: "https://ellekit.space/dopamine/",
    about: "app, needs no computer after setup",
};
pub static PALERA1N: Tool = Tool {
    name: "palera1n",
    site: "https://palera.in/",
    about: "run from a Mac or Linux computer",
};
pub static CHECKRA1N: Tool = Tool {
    name: "checkra1n",
    site: "https://checkra.in/",
    about: "run from a Mac or Linux computer",
};

/// Chips that the tools treat alike
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chips {
    A7,
    A8ToA11,
    /// Apple TV HD and the first Apple TV 4K
    OldAppleTv,
    A12ToA13,
    A14ToA17,
    Newer,
}

pub struct Support {
    pub chips: Chips,
    pub from: &'static str,
    /// The last version that works, if there is one
    pub to: Option<&'static str>,
    pub tool: &'static Tool,
}

const fn support(
    chips: Chips,
    from: &'static str,
    to: Option<&'static str>,
    tool: &'static Tool,
) -> Support {
    Support {
        chips,
        from,
        to,
        tool,
    }
}

/// Newest chips first
pub static SUPPORT: [Support; 8] = [
    support(Chips::A14ToA17, "15.0", Some("17.3.1"), &DOPAMINE),
    support(Chips::A12ToA13, "26.0", Some("26.0.1"), &DOPAMINE),
    support(Chips::A12ToA13, "15.0", Some("18.7.1"), &DOPAMINE),
    support(Chips::A8ToA11, "15.0", Some("18.7.1"), &DOPAMINE),
    support(Chips::A8ToA11, "15.0", None, &PALERA1N),
    support(Chips::A8ToA11, "12.0", Some("14.8.1"), &CHECKRA1N),
    support(Chips::A7, "12.0", Some("14.8.1"), &CHECKRA1N),
    support(Chips::OldAppleTv, "15.0", None, &PALERA1N),
];

impl Chips {
    /// None for devices that jailbreaks are not about, such as a HomePod.
    pub fn of(identifier: &str) -> Option<Self> {
        let digits = identifier.find(|c: char| c.is_ascii_digit())?;
        let (name, number) = identifier.split_at(digits);
        let generation: u32 = number.split(',').next()?.parse().ok()?;
        Some(match (name, generation) {
            ("iPhone", 6) | ("iPad", 4) => Self::A7,
            ("iPhone", 7..=10) | ("iPad", 5..=7) | ("iPod", 7..=9) => Self::A8ToA11,
            ("iPhone", 11..=12) | ("iPad", 8 | 11 | 12) => Self::A12ToA13,
            ("iPhone", 13..=16) | ("iPad", 13..=14) => Self::A14ToA17,
            ("iPhone", 17..) | ("iPad", 15..) => Self::Newer,
            ("AppleTV", 5..=6) => Self::OldAppleTv,
            ("AppleTV", 7..) => Self::Newer,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::A7 => "A7",
            Self::A8ToA11 => "A8 to A11",
            Self::OldAppleTv => "A8, A10X",
            Self::A12ToA13 => "A12, A13",
            Self::A14ToA17 => "A14 to A17, M1, M2",
            Self::Newer => "A18, M3 and newer",
        }
    }

    pub fn devices(self) -> &'static str {
        match self {
            Self::A7 => "iPhone 5s, iPad Air, mini 2 and 3",
            Self::A8ToA11 => "iPhone 6 to X, iPad 5 to 7",
            Self::OldAppleTv => "Apple TV HD and first Apple TV 4K",
            Self::A12ToA13 => "iPhone XR to 11, SE 2, iPad 8 and 9",
            Self::A14ToA17 => "iPhone 12 to 15, SE 3, iPad 10",
            Self::Newer => "iPhone 16 and later",
        }
    }

    pub fn tools(self, version: &str) -> Vec<&'static Tool> {
        let version = parts(version);
        SUPPORT
            .iter()
            .filter(|support| {
                support.chips == self
                    && parts(support.from) <= version
                    && support.to.is_none_or(|to| version <= parts(to))
            })
            .map(|support| support.tool)
            .collect()
    }
}

fn parts(version: &str) -> [u32; 3] {
    let mut numbers = version.split('.').map(|part| part.parse().unwrap_or(0));
    std::array::from_fn(|_| numbers.next().unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_tools_for_a_device() {
        for (identifier, version, tools) in [
            ("iPhone17,3", "27.2.1", vec![]),
            ("iPhone12,1", "18.7.1", vec!["Dopamine"]),
            ("iPhone12,1", "18.7.2", vec![]),
            ("iPhone12,1", "26.0.1", vec!["Dopamine"]),
            ("iPhone12,1", "26.1", vec![]),
            ("iPhone14,2", "17.3.1", vec!["Dopamine"]),
            ("iPhone14,2", "17.4", vec![]),
            ("iPhone10,3", "16.7.12", vec!["Dopamine", "palera1n"]),
            ("iPhone10,3", "14.8.1", vec!["checkra1n"]),
            ("iPad7,11", "18.7.13", vec!["palera1n"]),
            ("iPhone6,1", "12.5.7", vec!["checkra1n"]),
            ("AppleTV6,2", "18.2", vec!["palera1n"]),
            ("AppleTV14,1", "26.5", vec![]),
        ] {
            let found: Vec<_> = Chips::of(identifier)
                .unwrap()
                .tools(version)
                .iter()
                .map(|tool| tool.name)
                .collect();
            assert_eq!(found, tools, "{identifier} {version}");
        }
        assert_eq!(Chips::of("AudioAccessory5,1"), None);
        assert_eq!(Chips::of("Mac16,1"), None);
    }
}
