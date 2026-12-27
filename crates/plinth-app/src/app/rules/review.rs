//! The manual run uses the same routes as the watcher. Only checked rows
//! contribute to the preview's layout and the eventual undo entry.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use plinth_core::Rect;
use plinth_core::review::{Review, ReviewRow, ReviewStage, counted};

use super::{Destination, Route};

pub(super) struct RuleReview {
    pub stage: ReviewStage,
    pub routes: Vec<Route>,
}

impl RuleReview {
    fn selected(&self) -> impl Iterator<Item = &Route> {
        self.routes.iter().filter(|route| route.checked)
    }

    fn new_spaces(&self) -> impl Iterator<Item = (usize, String)> {
        let mut seen = HashSet::new();
        self.selected()
            .filter_map(move |route| match &route.destination {
                Destination::New(title) if seen.insert(route.rule) => {
                    Some((route.rule, title.clone()))
                }
                _ => None,
            })
    }

    pub fn placements(&self) -> HashMap<usize, Rect> {
        self.new_spaces()
            .map(|(index, _)| index)
            .zip(self.new_rects())
            .collect()
    }
}

impl Review for RuleReview {
    fn stage(&self) -> &ReviewStage {
        &self.stage
    }

    fn stage_mut(&mut self) -> &mut ReviewStage {
        &mut self.stage
    }

    fn rows(&self) -> Vec<ReviewRow> {
        self.routes
            .iter()
            .map(|route| {
                let into_space = |target: String| {
                    if route.moves() {
                        format!("Move shortcut into {target}")
                    } else {
                        format!("Add shortcut to {target} and keep the original")
                    }
                };
                let detail = match &route.destination {
                    Destination::Lens(_, to) => format!("Move to {}", to.display()),
                    Destination::Space(id, title) => into_space(format!("{title} (#{})", id.0)),
                    Destination::New(title) => into_space(format!("new space “{title}”")),
                };
                ReviewRow {
                    text: route
                        .path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    detail,
                    checked: route.checked,
                    heading: false,
                    app: None,
                }
            })
            .collect()
    }

    fn set_checked(&mut self, row: usize, checked: bool) {
        if let Some(route) = self.routes.get_mut(row) {
            route.checked = checked;
        }
    }

    fn titles(&self) -> Vec<String> {
        self.new_spaces().map(|(_, title)| title).collect()
    }

    fn leaving(&self) -> Vec<&Path> {
        self.selected()
            .filter(|route| route.moves())
            .map(|route| route.path.as_path())
            .collect()
    }

    fn summary(&self) -> String {
        let moved = self.leaving().len();
        let linked = self.selected().count() - moved;
        format!(
            "Move {} and create {}.",
            counted(moved, "file"),
            counted(linked, "shortcut")
        )
    }

    fn is_empty(&self) -> bool {
        self.selected().next().is_none()
    }
}
