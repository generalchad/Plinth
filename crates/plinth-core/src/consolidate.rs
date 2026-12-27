//! Rules that sort desktop files by type, name, or age (ROADMAP D41).
//!
//! Only the matching lives here: core does no IO, so the caller supplies what
//! the file system knows and carries out the action. The one-time desktop
//! cleanup (ROADMAP D54) matches with the same conditions but never reads or
//! runs a user's rules.

use std::path::Path;

use serde::{Deserialize, Deserializer, Serialize};

use crate::id::SpaceId;
use crate::lenient::Lenient;
use crate::source::{MAX_MODIFIED_WITHIN_DAYS, clamp_patterns};
use crate::wildcard;

/// The most rules kept, so a hand-edited file cannot make each file's match
/// expensive.
pub const MAX_CONSOLIDATE_RULES: usize = 64;
/// The longest title a rule gives a new space, in characters.
pub const MAX_RULE_TITLE_CHARS: usize = 260;
const SECS_PER_DAY: u64 = 24 * 60 * 60;

/// What a condition sees of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleEntry<'a> {
    /// The file's name on disk, extension included.
    pub name: &'a str,
    /// Creation time in seconds since the Unix epoch, when it is known.
    pub created: Option<u64>,
}

/// One rule: files that meet `condition` get `action`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsolidateRule {
    pub condition: RuleCondition,
    pub action: RuleAction,
}

/// Which files a rule covers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RuleCondition {
    /// The file's extension is one of these, without case. A leading dot is
    /// optional.
    Extension { extensions: Vec<String> },
    /// The file's name matches one of these `*`/`?` patterns, without case.
    Name { patterns: Vec<String> },
    /// The file was created at most this many days ago.
    CreatedWithin { days: u32 },
    /// The file was created more than this many days ago.
    OlderThan { days: u32 },
    /// A condition from a newer build. It covers no file.
    #[serde(other)]
    Unknown,
}

/// What happens to a file a rule covers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RuleAction {
    /// Put it in this space or lens.
    MoveTo { space: SpaceId },
    /// Put it in a new space with this title.
    NewSpace { title: String },
    /// Leave it loose, whatever later rules say. An action from a newer build
    /// reads as this one, so a file is never sent somewhere the user did not
    /// choose.
    #[serde(other)]
    Ignore,
}

impl RuleCondition {
    /// Whether `entry` meets the condition at `now`, in seconds since the Unix
    /// epoch. A file with no known creation time meets no age condition; one
    /// from the future counts as new.
    pub fn matches(&self, entry: RuleEntry<'_>, now: u64) -> bool {
        let age = entry.created.map(|created| now.saturating_sub(created));
        let limit = |days: u32| u64::from(days) * SECS_PER_DAY;
        match self {
            Self::Extension { extensions } => Path::new(entry.name)
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| {
                    let extension = extension.to_lowercase();
                    extensions
                        .iter()
                        .any(|wanted| wanted.trim_start_matches('.').to_lowercase() == extension)
                }),
            Self::Name { patterns } => patterns
                .iter()
                .any(|pattern| wildcard::matches(pattern, entry.name)),
            Self::CreatedWithin { days } => age.is_some_and(|age| age <= limit(*days)),
            Self::OlderThan { days } => age.is_some_and(|age| age > limit(*days)),
            Self::Unknown => false,
        }
    }

    fn clamped(self) -> Self {
        match self {
            Self::Extension { extensions } => Self::Extension {
                extensions: clamp_patterns(extensions),
            },
            Self::Name { patterns } => Self::Name {
                patterns: clamp_patterns(patterns),
            },
            Self::CreatedWithin { days } => Self::CreatedWithin {
                days: days.min(MAX_MODIFIED_WITHIN_DAYS),
            },
            Self::OlderThan { days } => Self::OlderThan {
                days: days.min(MAX_MODIFIED_WITHIN_DAYS),
            },
            Self::Unknown => Self::Unknown,
        }
    }
}

impl RuleAction {
    fn clamped(self) -> Self {
        match self {
            Self::NewSpace { title } => Self::NewSpace {
                title: title.chars().take(MAX_RULE_TITLE_CHARS).collect(),
            },
            action @ (Self::MoveTo { .. } | Self::Ignore) => action,
        }
    }
}

/// Keep the winning position so a new space can be bound to the exact rule
/// that created it, even when two rules request the same title.
pub fn evaluate_rules<'a>(
    rules: &'a [ConsolidateRule],
    entry: RuleEntry<'_>,
    now: u64,
) -> Option<(usize, &'a RuleAction)> {
    rules
        .iter()
        .enumerate()
        .find(|(_, rule)| rule.condition.matches(entry, now))
        .map(|(index, rule)| (index, &rule.action))
}

/// `rules` made safe to run on every new file: at most
/// `MAX_CONSOLIDATE_RULES`, each with its lists, days, and title capped.
pub fn clamp_rules(rules: Vec<ConsolidateRule>) -> Vec<ConsolidateRule> {
    rules
        .into_iter()
        .take(MAX_CONSOLIDATE_RULES)
        .map(|rule| ConsolidateRule {
            condition: rule.condition.clamped(),
            action: rule.action.clamped(),
        })
        .collect()
}

/// Reads a rule list, dropping a rule this build cannot read at all rather
/// than failing the whole file.
pub fn known_rules<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<ConsolidateRule>, D::Error> {
    Ok(Vec::<Lenient<ConsolidateRule>>::deserialize(deserializer)?
        .into_iter()
        .filter_map(|rule| match rule {
            Lenient::Valid(rule) => Some(rule),
            Lenient::Invalid(_) => None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_000 * SECS_PER_DAY;

    fn named(name: &str) -> RuleEntry<'_> {
        RuleEntry {
            name,
            created: None,
        }
    }

    fn aged(days: u64, extra_secs: u64) -> RuleEntry<'static> {
        RuleEntry {
            name: "a.txt",
            created: Some(NOW - days * SECS_PER_DAY - extra_secs),
        }
    }

    fn extension(list: &[&str]) -> RuleCondition {
        RuleCondition::Extension {
            extensions: list.iter().map(|&text| text.to_owned()).collect(),
        }
    }

    fn name(list: &[&str]) -> RuleCondition {
        RuleCondition::Name {
            patterns: list.iter().map(|&text| text.to_owned()).collect(),
        }
    }

    fn rule(condition: RuleCondition, action: RuleAction) -> ConsolidateRule {
        ConsolidateRule { condition, action }
    }

    #[test]
    fn an_extension_matches_whole_and_without_case() {
        let images = extension(&["png", ".JPG"]);
        assert!(images.matches(named("a.PNG"), NOW));
        assert!(images.matches(named("a.b.jpg"), NOW));
        assert!(!images.matches(named("a.jpeg"), NOW));
        assert!(!images.matches(named("png"), NOW));
        // A dotfile has no extension, only a name.
        assert!(!images.matches(named(".png"), NOW));
        assert!(!extension(&[]).matches(named("a.png"), NOW));
    }

    #[test]
    fn a_name_matches_any_of_its_patterns() {
        let reports = name(&["report*.pdf", "??.txt"]);
        assert!(reports.matches(named("Report 2026.PDF"), NOW));
        assert!(reports.matches(named("ab.txt"), NOW));
        assert!(!reports.matches(named("abc.txt"), NOW));
    }

    #[test]
    fn age_splits_at_the_day_limit_and_needs_a_known_time() {
        let recent = RuleCondition::CreatedWithin { days: 7 };
        let old = RuleCondition::OlderThan { days: 7 };
        for (entry, is_recent) in [(aged(0, 0), true), (aged(7, 0), true), (aged(7, 1), false)] {
            assert_eq!(recent.matches(entry, NOW), is_recent, "{entry:?}");
            assert_eq!(old.matches(entry, NOW), !is_recent, "{entry:?}");
        }
        let future = RuleEntry {
            name: "a.txt",
            created: Some(NOW + 60),
        };
        assert!(recent.matches(future, NOW));
        assert!(!recent.matches(named("a.txt"), NOW));
        assert!(!old.matches(named("a.txt"), NOW));
    }

    #[test]
    fn the_first_rule_that_covers_a_file_wins() {
        let rules = [
            rule(name(&["keep*"]), RuleAction::Ignore),
            rule(
                extension(&["png"]),
                RuleAction::MoveTo { space: SpaceId(3) },
            ),
            rule(
                name(&["*"]),
                RuleAction::NewSpace {
                    title: "Rest".into(),
                },
            ),
        ];
        assert_eq!(
            evaluate_rules(&rules, named("keep.png"), NOW),
            Some((0, &RuleAction::Ignore))
        );
        assert_eq!(
            evaluate_rules(&rules, named("trip.png"), NOW),
            Some((1, &RuleAction::MoveTo { space: SpaceId(3) }))
        );
        assert_eq!(
            evaluate_rules(&rules, named("notes.txt"), NOW),
            Some((
                2,
                &RuleAction::NewSpace {
                    title: "Rest".into()
                }
            ))
        );
        assert_eq!(evaluate_rules(&rules[..2], named("notes.txt"), NOW), None);
        assert_eq!(evaluate_rules(&[], named("notes.txt"), NOW), None);
    }

    #[test]
    fn clamping_caps_the_rules_and_everything_in_them() {
        let long = "x".repeat(MAX_RULE_TITLE_CHARS + 10);
        let rules = vec![
            rule(
                RuleCondition::OlderThan { days: u32::MAX },
                RuleAction::NewSpace { title: long },
            );
            MAX_CONSOLIDATE_RULES + 5
        ];
        let kept = clamp_rules(rules);
        assert_eq!(kept.len(), MAX_CONSOLIDATE_RULES);
        assert_eq!(
            kept[0],
            rule(
                RuleCondition::OlderThan {
                    days: MAX_MODIFIED_WITHIN_DAYS
                },
                RuleAction::NewSpace {
                    title: "x".repeat(MAX_RULE_TITLE_CHARS)
                },
            )
        );
        let patterns = clamp_rules(vec![rule(
            name(&["", "  *.png ", "*.png"]),
            RuleAction::Ignore,
        )]);
        assert_eq!(patterns[0].condition, name(&["*.png"]));
    }
}
