//! Fails when `plinth-config::POLICIES` and the Group Policy templates in
//! `packaging/policy/` fall out of step (ROADMAP F-83, D48).
//!
//! Every policy Plinth reads must have a matching `<policy>` entry in
//! `Plinth.admx` targeting `POLICY_SUBKEY`, matching value type/variants, and
//! every `$(string.*)` and `$(presentation.*)` reference resolved in
//! `en-US/Plinth.adml`. Extra ADMX policies that the code does not read also
//! fail, so templates never drift from the reader.

use std::collections::HashSet;
use std::fs;

use plinth_config::{MAX_POLICY_TEXT_LEN, POLICIES, POLICY_SUBKEY, PolicyValueKind};

use super::support::workspace_root;

const ADMX_PATH: &str = "packaging/policy/Plinth.admx";
const ADML_PATH: &str = "packaging/policy/en-US/Plinth.adml";

#[test]
fn every_policy_has_a_complete_admx_and_adml_entry() {
    let root = workspace_root();
    let admx = fs::read_to_string(root.join(ADMX_PATH))
        .unwrap_or_else(|error| panic!("cannot read {ADMX_PATH}: {error}"));
    let adml = fs::read_to_string(root.join(ADML_PATH))
        .unwrap_or_else(|error| panic!("cannot read {ADML_PATH}: {error}"));

    assert!(
        admx.contains(&format!(r#"key="{POLICY_SUBKEY}""#)),
        "{ADMX_PATH} must target key=\"{POLICY_SUBKEY}\""
    );

    let admx_policies = extract_policy_blocks(&admx);
    let expected: HashSet<&str> = POLICIES.iter().map(|spec| spec.value_name).collect();
    let found: HashSet<&str> = admx_policies.iter().map(|(name, _)| *name).collect();

    let missing: Vec<&&str> = expected.difference(&found).collect();
    let extra: Vec<&&str> = found.difference(&expected).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "ADMX policies must match plinth_config::POLICIES exactly.\n\
         Missing from {ADMX_PATH}: {missing:?}\n\
         Unknown in {ADMX_PATH}: {extra:?}"
    );

    for spec in POLICIES {
        let name = spec.value_name;
        let block = admx_policies
            .iter()
            .find(|(policy_name, _)| *policy_name == name)
            .map(|(_, block)| *block)
            .expect("checked above");
        assert!(
            block.contains(&format!(r#"key="{POLICY_SUBKEY}""#)),
            "{name}: must target key=\"{POLICY_SUBKEY}\""
        );
        assert!(
            block.contains(r#"class="Both""#),
            "{name}: must apply to both HKLM and HKCU (class=\"Both\")"
        );
        assert!(
            block.contains(&format!(r#"valueName="{name}""#)),
            "{name}: must write registry valueName=\"{name}\""
        );
        match spec.kind {
            PolicyValueKind::Bool => {
                assert!(
                    block.contains(r#"<enabledValue>"#)
                        && block.contains(r#"<decimal value="1" />"#)
                        && block.contains(r#"<disabledValue>"#)
                        && block.contains(r#"<decimal value="0" />"#),
                    "{name}: bool policy must define enabledValue=1 and disabledValue=0"
                );
            }
            PolicyValueKind::Enum(variants) => {
                assert!(
                    block.contains(&format!(r#"<enum id="{name}" valueName="{name}""#)),
                    "{name}: enum policy must define <enum id=\"{name}\" valueName=\"{name}\""
                );
                for variant in variants {
                    assert!(
                        block.contains(&format!("<string>{variant}</string>")),
                        "{name}: enum policy must include variant <string>{variant}</string>"
                    );
                }
                assert!(
                    adml.contains(&format!(r#"<dropdownList refId="{name}""#)),
                    "{name}: ADML must define <dropdownList refId=\"{name}\""
                );
            }
            PolicyValueKind::Text => {
                assert!(
                    block.contains(&format!(
                        r#"<text id="{name}" valueName="{name}" maxLength="{MAX_POLICY_TEXT_LEN}""#
                    )),
                    "{name}: text policy must bound maxLength=\"{MAX_POLICY_TEXT_LEN}\""
                );
                assert!(
                    adml.contains(&format!(r#"<textBox refId="{name}">"#)),
                    "{name}: ADML must define <textBox refId=\"{name}\">"
                );
            }
        }
    }

    for id in extract_references(&admx, "$(string.") {
        assert!(
            adml.contains(&format!(r#"<string id="{id}">"#)),
            "{ADMX_PATH} references $(string.{id}), missing from {ADML_PATH}"
        );
    }
    for id in extract_references(&admx, "$(presentation.") {
        assert!(
            adml.contains(&format!(r#"<presentation id="{id}">"#)),
            "{ADMX_PATH} references $(presentation.{id}), missing from {ADML_PATH}"
        );
    }
}

/// Extracts `(policy_name, full_policy_xml_slice)` for every `<policy ...>...</policy>`.
fn extract_policy_blocks(admx: &str) -> Vec<(&str, &str)> {
    let mut blocks = Vec::new();
    let mut rest = admx;
    while let Some(start) = rest.find("<policy ") {
        let slice = &rest[start..];
        let end = slice
            .find("</policy>")
            .map(|idx| idx + "</policy>".len())
            .expect("unclosed <policy> in Plinth.admx");
        let block = &slice[..end];
        let name = extract_attr(block, "name").expect("<policy> missing name attribute");
        blocks.push((name, block));
        rest = &slice[end..];
    }
    blocks
}

fn extract_attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
    let needle = format!(r#"{attr}=""#);
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')?;
    Some(&tag[start..start + end])
}

fn extract_references<'a>(text: &'a str, prefix: &str) -> Vec<&'a str> {
    let mut refs = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(prefix) {
        let after = &rest[start + prefix.len()..];
        let end = after.find(')').expect("unclosed $(...) reference");
        refs.push(&after[..end]);
        rest = &after[end + 1..];
    }
    refs
}
