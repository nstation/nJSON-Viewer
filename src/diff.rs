use serde_json::Value;
use std::collections::BTreeSet;

use crate::stats::join_path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DifferenceKind {
    Added,
    Removed,
    Changed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    pub path: String,
    pub kind: DifferenceKind,
    pub left: Option<Value>,
    pub right: Option<Value>,
}

#[derive(Clone, Debug, Default)]
pub struct DiffSummary {
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
}

pub fn compare(left: &Value, right: &Value) -> Vec<Difference> {
    fn visit(
        left: Option<&Value>,
        right: Option<&Value>,
        path: &str,
        output: &mut Vec<Difference>,
    ) {
        match (left, right) {
            (None, Some(right)) => output.push(Difference {
                path: path.to_owned(),
                kind: DifferenceKind::Added,
                left: None,
                right: Some(right.clone()),
            }),
            (Some(left), None) => output.push(Difference {
                path: path.to_owned(),
                kind: DifferenceKind::Removed,
                left: Some(left.clone()),
                right: None,
            }),
            (Some(Value::Object(left)), Some(Value::Object(right))) => {
                let keys: BTreeSet<_> = left.keys().chain(right.keys()).collect();
                for key in keys {
                    visit(left.get(key), right.get(key), &join_path(path, key), output);
                }
            }
            (Some(Value::Array(left)), Some(Value::Array(right))) => {
                for index in 0..left.len().max(right.len()) {
                    visit(
                        left.get(index),
                        right.get(index),
                        &format!("{path}[{index}]"),
                        output,
                    );
                }
            }
            (Some(left), Some(right)) if left != right => output.push(Difference {
                path: path.to_owned(),
                kind: DifferenceKind::Changed,
                left: Some(left.clone()),
                right: Some(right.clone()),
            }),
            _ => {}
        }
    }

    let mut output = Vec::new();
    visit(Some(left), Some(right), "$", &mut output);
    output
}

pub fn summarize(differences: &[Difference]) -> DiffSummary {
    let mut summary = DiffSummary::default();
    for difference in differences {
        match difference.kind {
            DifferenceKind::Added => summary.added += 1,
            DifferenceKind::Removed => summary.removed += 1,
            DifferenceKind::Changed => summary.changed += 1,
        }
    }
    summary
}

pub fn short_value(value: Option<&Value>) -> String {
    match value {
        None => "—".to_owned(),
        Some(Value::String(value)) => format!("\"{value}\""),
        Some(value) => {
            let text = value.to_string();
            if text.chars().count() > 120 {
                format!("{}…", text.chars().take(120).collect::<String>())
            } else {
                text
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ignores_object_property_order() {
        assert!(compare(&json!({"a":1,"b":2}), &json!({"b":2,"a":1})).is_empty());
    }

    #[test]
    fn array_order_is_significant() {
        let differences = compare(&json!([1, 2]), &json!([2, 1]));
        assert_eq!(differences.len(), 2);
        assert!(
            differences
                .iter()
                .all(|item| item.kind == DifferenceKind::Changed)
        );
    }

    #[test]
    fn classifies_added_removed_and_changed() {
        let differences = compare(
            &json!({"removed":1,"changed":1}),
            &json!({"added":2,"changed":2}),
        );
        let summary = summarize(&differences);
        assert_eq!((summary.added, summary.removed, summary.changed), (1, 1, 1));
    }
}
