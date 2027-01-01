//! The Animations settings page and the startup animation rows.

use plinth_config::EffectPack;
use plinth_core::animation::ResolvedEffect;

use super::ids::field;
use super::setting::{Control, Env, Setting};
use super::tables::{ANIMATION_CARDS, AnimationCard, STARTUP_ORDERS};
use super::*;
use super::{index_of, labels};

/// The note atop the Animations page: what is grey while Windows' "Animation
/// effects" is on, or why everything is when it is off.
const ANIMATIONS_ON_NOTE: &str = "Plinth plays these while Windows' \u{201c}Animation \
     effects\u{201d} is on. An option the chosen effect does not use is grey.";
const ANIMATIONS_OFF_NOTE: &str = "Windows' \u{201c}Animation effects\u{201d} is off, so \
     Plinth does not animate. Turn it on in Windows to choose here.";

/// The Animations page: what Windows allows, then a card per kind (ROADMAP
/// D12) in `ANIMATION_CARDS` order. Each shows the options its kind offers,
/// greyed while the chosen effect does not use them, and every choice is
/// greyed while Windows' switch is off.
pub(super) fn animations_page(
    animations: &Animations,
    effects: &[EffectPack],
    env: &Env,
) -> SettingsPage {
    let note = if env.system_animations {
        ANIMATIONS_ON_NOTE
    } else {
        ANIMATIONS_OFF_NOTE
    };
    let mut fields = vec![
        Field::note(field::ANIMATIONS_NOTE, note),
        // Buttons have a fixed width; the note above says what this opens.
        Field::button(
            field::ANIMATIONS_OPEN_WINDOWS,
            "",
            "Windows settings\u{2026}",
        ),
    ];
    for card in &ANIMATION_CARDS {
        fields.extend(animation_card(card, animations, effects, env));
    }
    SettingsPage {
        title: "Animations".into(),
        fields,
    }
}

fn animation_card(
    card: &AnimationCard,
    animations: &Animations,
    effects: &[EffectPack],
    env: &Env,
) -> Vec<Field> {
    let system_on = env.system_animations;
    let spec = card.kind.spec();
    let settings = animations.get(card.kind);
    let resolved = animations.resolve(card.kind);
    let animates = system_on && !resolved.effect.is_none();
    // A kind that follows another shows that kind's options, greyed: they are
    // edited on its card.
    let own = matches!(
        settings.effect,
        EffectChoice::Effect(_) | EffectChoice::File(_)
    );
    let effect_uses = |option| match &resolved.effect {
        ResolvedEffect::Builtin(effect) => effect.uses(option),
        ResolvedEffect::File(file) => effects
            .iter()
            .find(|pack| pack.matches_file(file))
            .is_some_and(|pack| pack.file.recipe.uses(option)),
    };
    let option_enabled = |option| animates && own && effect_uses(option);

    let choices = card.choices(effects, Offered::Listed, Some(&settings.effect));
    let choice_labels: Vec<String> = choices
        .iter()
        .map(|choice| card.choice_label(choice, effects))
        .collect();
    let choice_refs: Vec<&str> = choice_labels.iter().map(String::as_str).collect();
    let selected = choices
        .iter()
        .position(|choice| choice.matches(&settings.effect))
        .unwrap_or(0);

    let mut fields = vec![
        Field::heading(card.heading_id, card.heading),
        Field::choice(card.effect, "Effect", &choice_refs, selected).enabled(system_on),
        Field::slider(
            card.duration,
            "Duration (ms)",
            (DURATION_MS_RANGE.0.into(), DURATION_MS_RANGE.1.into()),
            settings.duration_ms.into(),
        )
        .editable()
        .enabled(animates),
    ];
    if spec.options.contains(&EffectOption::Detail) {
        fields.push(
            Field::slider(
                card.detail,
                "Detail",
                (DETAIL_RANGE.0.into(), DETAIL_RANGE.1.into()),
                resolved.detail.into(),
            )
            .suffix("")
            .marks(vec![
                SliderMark::new(DETAIL_RANGE.0.into(), "Fine"),
                SliderMark::new(DETAIL_RANGE.1.into(), "Coarse"),
            ])
            .enabled(option_enabled(EffectOption::Detail)),
        );
    }
    if spec.options.contains(&EffectOption::Direction) {
        fields.push(
            Field::choice(
                card.direction,
                "Direction",
                &labels(&EDGES),
                index_of(&EDGES, resolved.direction),
            )
            .enabled(option_enabled(EffectOption::Direction)),
        );
    }
    if spec.startup {
        fields.extend(
            ANIMATION_SETTINGS
                .iter()
                .map(|row| row.field(animations, env)),
        );
    }
    fields
}

/// The Startup card's rows after its own options: the order spaces appear
/// in and the delay between them. `apply_animation_edit` applies them, for
/// the settings window and the debug window both.
pub(super) const ANIMATION_SETTINGS: &[Setting<Animations>] = &[STARTUP_ORDER, STAGGER];

/// Whether the startup animation plays: Windows animates, and its effect,
/// its own or the one it follows, is not None.
fn startup_animates(animations: &Animations, env: &Env) -> bool {
    env.system_animations && !animations.resolve(Kind::Startup).effect.is_none()
}

const STARTUP_ORDER: Setting<Animations> = Setting {
    id: field::ANIM_STARTUP_ORDER,
    label: "At startup",
    effect: FieldEffect::Pending,
    enabled: startup_animates,
    control: Control::Choice {
        options: || labels(&STARTUP_ORDERS),
        get: |animations, _| index_of(&STARTUP_ORDERS, animations.startup),
        set: |animations, index, _| animations.startup = STARTUP_ORDERS[index].0,
    },
};

/// Only spaces that appear one after another have a delay between them.
const STAGGER: Setting<Animations> = Setting {
    id: field::ANIM_STAGGER,
    label: "Delay between spaces (ms)",
    effect: FieldEffect::Pending,
    enabled: |animations, env| {
        startup_animates(animations, env) && animations.startup == StartupOrder::OneAfterAnother
    },
    control: Control::Range {
        range: (STAGGER_MS_RANGE.0 as i32, STAGGER_MS_RANGE.1 as i32),
        get: |animations, _| animations.stagger_ms.into(),
        set: |animations, value, _| animations.stagger_ms = value as u16,
        suffix: "%",
        editable: true,
        marks: &[],
    },
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::setting;

    #[test]
    fn every_animation_row_shows_back_what_it_applied() {
        setting::check_rows_show_back_what_they_apply(
            ANIMATION_SETTINGS,
            Animations::default,
            &Env::default(),
        );
    }

    #[test]
    fn the_startup_rows_grey_while_windows_does_not_animate() {
        let animations = Animations {
            startup: StartupOrder::OneAfterAnother,
            ..Animations::default()
        };
        let on = Env {
            system_animations: true,
            ..Env::default()
        };
        for row in ANIMATION_SETTINGS {
            assert!(row.field(&animations, &on).enabled, "{}", row.label);
            assert!(
                !row.field(&animations, &Env::default()).enabled,
                "{}",
                row.label
            );
        }
    }
}
