//! The Rules page. Typing edits a draft. Add or Update puts a complete
//! rule in the pending list, which follows the usual Apply and Cancel.

use plinth_core::consolidate::{
    ConsolidateRule, MAX_CONSOLIDATE_RULES, MAX_RULE_TITLE_CHARS, RuleAction, RuleCondition,
};
use plinth_core::source::{MAX_MODIFIED_WITHIN_DAYS, MAX_PATTERN_LEN, MAX_PATTERNS};

use super::pages::{format_patterns, parse_patterns};
use super::setting::{Control, Env, Setting};
use super::*;

pub(super) const ENABLED: Setting<Config> = Setting {
    id: field::RULES_ENABLED,
    label: "Apply rules to new desktop files",
    effect: FieldEffect::Pending,
    enabled: |_, _| true,
    control: Control::Toggle {
        get: |config, _| config.window.rules_enabled,
        set: |config, on, _| config.window.rules_enabled = on,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleButton {
    Up,
    Down,
    Delete,
    Save,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Match {
    #[default]
    Extension,
    Name,
    Within,
    Older,
    Unknown,
}

const MATCHES: [(Match, &str); 4] = [
    (Match::Extension, "File extension"),
    (Match::Name, "File name"),
    (Match::Within, "Created within the last"),
    (Match::Older, "Created more than"),
];

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Target {
    #[default]
    Ignore,
    New,
    Existing(SpaceId),
}

impl Target {
    fn label(self, config: &Config) -> String {
        match self {
            Self::Ignore => "Leave on desktop".into(),
            Self::New => "New space".into(),
            Self::Existing(id) => match config.desktop.space(id) {
                Some(space) => {
                    let kind = if space.is_lens() { "Lens" } else { "Space" };
                    format!("{kind} · {} (#{})", space.title(), id.0)
                }
                None => format!("Missing space (#{}), skipped", id.0),
            },
        }
    }

    fn choices(self, config: &Config) -> Vec<Self> {
        let mut targets = vec![Self::Ignore, Self::New];
        targets.extend(config.desktop.spaces().iter().map(|s| Self::Existing(s.id)));
        // A deleted destination must never silently select its neighbour.
        if !targets.contains(&self) {
            targets.push(self);
        }
        targets
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Editor {
    selected: Option<usize>,
    kind: Match,
    value: String,
    target: Target,
    title: String,
}

impl Editor {
    fn load(index: usize, rule: &ConsolidateRule) -> Self {
        let (kind, value) = match &rule.condition {
            RuleCondition::Extension { extensions } => {
                (Match::Extension, format_patterns(extensions))
            }
            RuleCondition::Name { patterns } => (Match::Name, format_patterns(patterns)),
            RuleCondition::CreatedWithin { days } => (Match::Within, days.to_string()),
            RuleCondition::OlderThan { days } => (Match::Older, days.to_string()),
            RuleCondition::Unknown => (Match::Unknown, String::new()),
        };
        let (target, title) = match &rule.action {
            RuleAction::Ignore => (Target::Ignore, String::new()),
            RuleAction::NewSpace { title } => (Target::New, title.clone()),
            RuleAction::MoveTo { space } => (Target::Existing(*space), String::new()),
        };
        Self {
            selected: Some(index),
            kind,
            value,
            target,
            title,
        }
    }

    fn summary(&self, config: &Config) -> String {
        let what = match self.kind {
            Match::Extension => format!("Extension {}", self.value),
            Match::Name => format!("Name {}", self.value),
            Match::Within => format!("Created within {} days", self.value),
            Match::Older => format!("Older than {} days", self.value),
            Match::Unknown => "Unsupported condition".into(),
        };
        let action = match self.target {
            Target::New => format!("New space “{}”", self.title),
            other => other.label(config),
        };
        format!("{what} → {action}")
    }

    pub(super) fn edit(&mut self, config: &Config, id: u32, value: &FieldValue) -> bool {
        match (id, value) {
            (field::RULE_LIST, FieldValue::Choice(0)) => *self = Self::default(),
            (field::RULE_LIST, FieldValue::Choice(row)) => {
                if let Some(rule) = config.window.consolidate_rules.get(row - 1) {
                    *self = Self::load(row - 1, rule);
                }
            }
            (field::RULE_CONDITION, FieldValue::Choice(index)) => {
                if let Some(&(kind, _)) = MATCHES.get(*index) {
                    self.kind = kind;
                }
            }
            (field::RULE_VALUE, FieldValue::Text(text)) => self.value.clone_from(text),
            (field::RULE_TARGET, FieldValue::Choice(index)) => {
                if let Some(&target) = self.target.choices(config).get(*index) {
                    self.target = target;
                }
            }
            (field::RULE_TITLE, FieldValue::Text(text)) => self.title.clone_from(text),
            _ => return false,
        }
        true
    }

    fn rule(&self, config: &Config) -> Result<ConsolidateRule, &'static str> {
        if self.selected.is_none() && config.window.consolidate_rules.len() >= MAX_CONSOLIDATE_RULES
        {
            return Err("The rule list is full. Remove a rule to add another.");
        }
        let condition = match self.kind {
            Match::Extension | Match::Name => {
                let patterns = parse_patterns(&self.value);
                if patterns.is_empty() {
                    return Err("Enter at least one extension or name pattern.");
                }
                if patterns.len() > MAX_PATTERNS
                    || patterns.iter().any(|p| p.chars().count() > MAX_PATTERN_LEN)
                {
                    return Err("Shorten the list or the individual patterns.");
                }
                if self.kind == Match::Name {
                    RuleCondition::Name { patterns }
                } else {
                    if patterns
                        .iter()
                        .any(|p| p.trim_start_matches('.').is_empty() || p.contains(['*', '?']))
                    {
                        return Err(
                            "Use extensions such as pdf or png. For wildcards, choose File name.",
                        );
                    }
                    RuleCondition::Extension {
                        extensions: patterns,
                    }
                }
            }
            Match::Within | Match::Older => {
                let days = self
                    .value
                    .trim()
                    .parse::<u32>()
                    .ok()
                    .filter(|days| *days <= MAX_MODIFIED_WITHIN_DAYS)
                    .ok_or("Enter a whole number of days in the range shown.")?;
                if self.kind == Match::Within {
                    RuleCondition::CreatedWithin { days }
                } else {
                    RuleCondition::OlderThan { days }
                }
            }
            Match::Unknown => return Err("Choose a supported condition to replace this rule."),
        };
        let action = match self.target {
            Target::Ignore => RuleAction::Ignore,
            Target::New => {
                let title = self.title.trim();
                if title.is_empty() || title.chars().count() > MAX_RULE_TITLE_CHARS {
                    return Err("Enter a short name for the new space.");
                }
                RuleAction::NewSpace {
                    title: title.to_owned(),
                }
            }
            Target::Existing(space) => {
                config
                    .desktop
                    .space(space)
                    .ok_or("This destination is missing. Choose another.")?;
                RuleAction::MoveTo { space }
            }
        };
        Ok(ConsolidateRule { condition, action })
    }
}

impl Session {
    pub fn bind_rule(&mut self, index: usize, space: SpaceId) {
        let edit = &mut self.rule_editor;
        if edit.selected == Some(index) && edit.target == Target::New {
            edit.target = Target::Existing(space);
        }
    }

    pub fn edit_rules(&mut self, config: &mut Config, button: RuleButton) {
        let edit = &mut self.rule_editor;
        let selected = edit.selected;
        let rules = &config.window.consolidate_rules;
        if selected.is_some_and(|i| i >= rules.len()) {
            return;
        }
        match (button, selected) {
            (RuleButton::Save, index) => {
                let Ok(rule) = edit.rule(config) else { return };
                let rules = &mut config.window.consolidate_rules;
                if let Some(index) = index {
                    rules[index] = rule;
                    *edit = Editor::load(index, &rules[index]);
                } else {
                    rules.push(rule);
                    *edit = Editor::default();
                }
            }
            (RuleButton::Delete, Some(index)) => {
                config.window.consolidate_rules.remove(index);
                *edit = Editor::default();
            }
            (RuleButton::Up, Some(i)) if i > 0 => {
                config.window.consolidate_rules.swap(i, i - 1);
                edit.selected = Some(i - 1);
            }
            (RuleButton::Down, Some(i)) if i + 1 < rules.len() => {
                config.window.consolidate_rules.swap(i, i + 1);
                edit.selected = Some(i + 1);
            }
            _ => return,
        }
        self.dirty = true;
    }
}

fn choice(id: u32, label: &str, options: &[String], selected: usize) -> Field {
    let names: Vec<_> = options.iter().map(String::as_str).collect();
    Field::choice(id, label, &names, selected)
}

pub(super) fn page(config: &Config, session: &Session, env: &Env) -> SettingsPage {
    let rules = &config.window.consolidate_rules;
    let edit = &session.rule_editor;
    let mut list = vec!["Add a new rule".into()];
    list.extend(
        rules
            .iter()
            .enumerate()
            .map(|(i, rule)| format!("{}. {}", i + 1, Editor::load(i, rule).summary(config))),
    );
    let selected = edit.selected;
    let targets = edit.target.choices(config);
    let target = targets.iter().position(|&t| t == edit.target).unwrap_or(0);
    let names: Vec<_> = targets.iter().map(|t| t.label(config)).collect();
    let mut kinds = MATCHES.to_vec();
    if edit.kind == Match::Unknown {
        kinds.push((Match::Unknown, "Unsupported condition"));
    }
    let hint = match edit.kind {
        Match::Extension => "Separate extensions with a semicolon, such as pdf; docx.".to_owned(),
        Match::Name => {
            "Use * for any text and ? for one character, such as Invoice-*.pdf.".to_owned()
        }
        Match::Within | Match::Older => {
            format!("Enter 0 to {MAX_MODIFIED_WITHIN_DAYS} days. Age is checked when rules run.")
        }
        Match::Unknown => "This condition is skipped.".to_owned(),
    };
    let action = match edit.target {
        Target::Ignore => "Leave the file in place and skip later rules.",
        Target::Existing(id) if config.desktop.space(id).is_some_and(Space::is_lens) => {
            "Move the file into the lens folder. This removes it from the desktop."
        }
        _ => {
            "Move .lnk files into the space. For other files, add a shortcut and keep the original."
        }
    };
    let draft = edit.rule(config);
    let note = draft
        .as_ref()
        .err()
        .copied()
        .unwrap_or("Add or update the rule before choosing Apply.");
    let save = if selected.is_some() {
        "Update rule"
    } else {
        "Add rule"
    };
    SettingsPage {
        title: "Rules".into(),
        fields: vec![
            Field::heading(field::RULES_HEADING, "Desktop files"),
            ENABLED.field(config, env),
            Field::note(
                field::RULES_NOTE,
                "The first match wins. A new space is created once and reused for later matches.",
            ),
            choice(
                field::RULE_LIST,
                "Rule order",
                &list,
                selected.map_or(0, |i| i + 1),
            ),
            Field::button(field::RULE_UP, "", "Move up").enabled(selected.is_some_and(|i| i > 0)),
            Field::button(field::RULE_DOWN, "", "Move down")
                .enabled(selected.is_some_and(|i| i + 1 < rules.len())),
            Field::button(field::RULE_DELETE, "", "Delete rule").enabled(selected.is_some()),
            Field::heading(field::RULE_EDITOR, "Rule details"),
            Field::choice(
                field::RULE_CONDITION,
                "Match",
                &labels(&kinds),
                index_of(&kinds, edit.kind),
            ),
            Field::text(field::RULE_VALUE, "Value", &edit.value),
            Field::note(field::RULE_HINT, hint),
            choice(field::RULE_TARGET, "Destination", &names, target),
            Field::note(field::RULE_ACTION_NOTE, action),
            Field::text(field::RULE_TITLE, "New space name", &edit.title)
                .enabled(edit.target == Target::New),
            Field::button(field::RULE_SAVE, "", save).enabled(draft.is_ok()),
            Field::note(field::RULE_RUN_NOTE, note),
            Field::note(
                field::RULE_PREVIEW,
                "Apply changes first. Review existing desktop files before running saved rules, even with automatic rules off.",
            ),
            Field::button(field::RULE_RUN, "", "Run rules now")
                .enabled(!rules.is_empty() && !session.dirty && !env.desktop_locked),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{apply, create_lens, create_space};
    use plinth_core::Rect;
    use plinth_core::consolidate::{RuleEntry, evaluate_rules};

    fn winner(config: &Config) -> Option<RuleAction> {
        let entry = RuleEntry {
            name: "keep.pdf",
            created: None,
        };
        evaluate_rules(&config.window.consolidate_rules, entry, 0).map(|(_, action)| action.clone())
    }

    #[test]
    fn rule_priority_is_pending_until_apply() {
        let mut config = Config::new();
        let mut session = Session::new(&config);
        assert_eq!(
            apply_field(
                &mut config,
                &mut session,
                field::RULES_ENABLED,
                FieldValue::Toggle(true),
                false
            ),
            FieldEffect::Pending
        );
        for (id, field) in [
            (field::RULE_VALUE, FieldValue::Text("pdf; docx".into())),
            (field::RULE_TARGET, FieldValue::Choice(1)),
            (field::RULE_TITLE, FieldValue::Text(" Work ".into())),
        ] {
            apply_field(&mut config, &mut session, id, field, false);
        }
        session.edit_rules(&mut config, RuleButton::Save);
        let work = RuleAction::NewSpace {
            title: "Work".into(),
        };
        assert_eq!(winner(&config), Some(work.clone()));
        session.commit(&config);
        let draft = &mut session.rule_editor;
        draft.edit(&config, field::RULE_CONDITION, &FieldValue::Choice(1));
        draft.edit(
            &config,
            field::RULE_VALUE,
            &FieldValue::Text("keep.*".into()),
        );
        assert!(!session.dirty);
        session.edit_rules(&mut config, RuleButton::Save);
        session
            .rule_editor
            .edit(&config, field::RULE_LIST, &FieldValue::Choice(2));
        session.edit_rules(&mut config, RuleButton::Up);
        assert_eq!(winner(&config), Some(RuleAction::Ignore));
        session.swap_committed(&mut config);
        assert_eq!(winner(&config), Some(work.clone()));
        session.swap_committed(&mut config);
        session.edit_rules(&mut config, RuleButton::Down);
        assert_eq!(winner(&config), Some(work.clone()));
        session.edit_rules(&mut config, RuleButton::Delete);
        assert_eq!(config.window.consolidate_rules.len(), 1);
        session.revert(&mut config);
        assert_eq!(winner(&config), Some(work));
        assert!(config.window.rules_enabled);
    }

    #[test]
    fn a_deleted_destination_never_redirects_to_a_space_with_the_same_name() {
        let mut config = Config::new();
        let rect = Rect::new(0, 0, 300, 200);
        let id = create_lens(&mut config.desktop, "Docs", rect, "C:/Docs");
        let other = create_space(&mut config.desktop, "Docs", rect);
        let mut session = Session::new(&config);
        session.rule_editor = Editor {
            target: Target::Existing(id),
            kind: Match::Older,
            value: "7".into(),
            ..Editor::default()
        };
        session.edit_rules(&mut config, RuleButton::Save);
        session
            .rule_editor
            .edit(&config, field::RULE_LIST, &FieldValue::Choice(1));
        assert_eq!(
            session.rule_editor.rule(&config).unwrap().action,
            RuleAction::MoveTo { space: id }
        );
        apply(&mut config.desktop, Command::DeleteSpace { id });
        assert!(session.rule_editor.rule(&config).is_err());
        assert!(session.rule_editor.summary(&config).contains("Missing"));
        session.edit_rules(&mut config, RuleButton::Save);
        assert_eq!(
            config.window.consolidate_rules[0].action,
            RuleAction::MoveTo { space: id }
        );
        session
            .rule_editor
            .edit(&config, field::RULE_TARGET, &FieldValue::Choice(2));
        session.edit_rules(&mut config, RuleButton::Save);
        assert_eq!(
            config.window.consolidate_rules[0].action,
            RuleAction::MoveTo { space: other }
        );
    }

    #[test]
    fn invalid_drafts_and_excess_rules_never_enter_the_list() {
        let mut config = Config::new();
        let mut session = Session::new(&config);
        for (kind, value) in [
            (Match::Extension, "*.pdf"),
            (Match::Name, " ; "),
            (Match::Within, "-1"),
            (Match::Older, "9999999"),
        ] {
            session.rule_editor.kind = kind;
            session.rule_editor.value = value.into();
            session.edit_rules(&mut config, RuleButton::Save);
        }
        assert!(config.window.consolidate_rules.is_empty());
        assert!(!session.dirty);
        session.rule_editor.value = "10".into();
        let rule = session.rule_editor.rule(&config).unwrap();
        config.window.consolidate_rules = vec![rule; MAX_CONSOLIDATE_RULES];
        session.edit_rules(&mut config, RuleButton::Save);
        assert_eq!(config.window.consolidate_rules.len(), MAX_CONSOLIDATE_RULES);
        assert!(!session.dirty);
    }
}
