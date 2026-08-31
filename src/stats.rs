use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct JsonStats {
    pub objects: usize,
    pub arrays: usize,
    pub properties: usize,
    pub strings: usize,
    pub numbers: usize,
    pub booleans: usize,
    pub nulls: usize,
    pub keys: BTreeMap<String, usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArrayInfo {
    pub path: String,
    pub length: usize,
    pub numeric_fields: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Aggregate {
    pub valid_count: usize,
    pub excluded_count: usize,
    pub sum: f64,
    pub average: Option<f64>,
    pub minimum: Option<f64>,
    pub maximum: Option<f64>,
}

pub fn calculate_stats(value: &Value) -> JsonStats {
    fn visit(value: &Value, stats: &mut JsonStats) {
        match value {
            Value::Object(map) => {
                stats.objects += 1;
                stats.properties += map.len();
                for (key, child) in map {
                    *stats.keys.entry(key.clone()).or_default() += 1;
                    visit(child, stats);
                }
            }
            Value::Array(values) => {
                stats.arrays += 1;
                for child in values {
                    visit(child, stats);
                }
            }
            Value::String(_) => stats.strings += 1,
            Value::Number(_) => stats.numbers += 1,
            Value::Bool(_) => stats.booleans += 1,
            Value::Null => stats.nulls += 1,
        }
    }

    let mut stats = JsonStats::default();
    visit(value, &mut stats);
    stats
}

pub fn find_arrays(value: &Value) -> Vec<ArrayInfo> {
    fn visit(value: &Value, path: &str, output: &mut Vec<ArrayInfo>) {
        match value {
            Value::Array(values) => {
                let mut fields = BTreeMap::new();
                for item in values {
                    if let Value::Object(map) = item {
                        for (key, value) in map {
                            if value.is_number() {
                                fields.insert(key.clone(), ());
                            }
                        }
                    }
                }
                output.push(ArrayInfo {
                    path: path.to_owned(),
                    length: values.len(),
                    numeric_fields: fields.into_keys().collect(),
                });
                for (index, child) in values.iter().enumerate() {
                    visit(child, &format!("{path}[{index}]"), output);
                }
            }
            Value::Object(map) => {
                for (key, child) in map {
                    visit(child, &join_path(path, key), output);
                }
            }
            _ => {}
        }
    }

    let mut output = Vec::new();
    visit(value, "$", &mut output);
    output
}

pub fn value_at_path<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    if path == "$" {
        return Some(root);
    }
    let mut current = root;
    let mut chars = path.strip_prefix('$')?.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '.' => {
                let mut key = String::new();
                while let Some(&next) = chars.peek() {
                    if next == '.' || next == '[' {
                        break;
                    }
                    key.push(chars.next().unwrap());
                }
                current = current.get(&key)?;
            }
            '[' => {
                let mut index = String::new();
                for next in chars.by_ref() {
                    if next == ']' {
                        break;
                    }
                    index.push(next);
                }
                current = current.get(index.parse::<usize>().ok()?)?;
            }
            _ => return None,
        }
    }
    Some(current)
}

pub fn aggregate_array_field(array: &Value, field: &str) -> Aggregate {
    let Some(items) = array.as_array() else {
        return Aggregate::default();
    };
    let mut aggregate = Aggregate::default();
    for item in items {
        let number = item
            .as_object()
            .and_then(|object| object.get(field))
            .and_then(Value::as_f64);
        if let Some(number) = number {
            aggregate.valid_count += 1;
            aggregate.sum += number;
            aggregate.minimum = Some(aggregate.minimum.map_or(number, |old| old.min(number)));
            aggregate.maximum = Some(aggregate.maximum.map_or(number, |old| old.max(number)));
        } else {
            aggregate.excluded_count += 1;
        }
    }
    if aggregate.valid_count > 0 {
        aggregate.average = Some(aggregate.sum / aggregate.valid_count as f64);
    }
    aggregate
}

pub fn join_path(parent: &str, key: &str) -> String {
    if key
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || character == '_')
    {
        format!("{parent}.{key}")
    } else {
        format!(
            "{parent}[{}]",
            serde_json::to_string(key).unwrap_or_default()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn counts_all_value_types() {
        let value = json!({"items":[{"n":1,"ok":true},{"n":null}],"title":"x"});
        let stats = calculate_stats(&value);
        assert_eq!(stats.objects, 3);
        assert_eq!(stats.arrays, 1);
        assert_eq!(stats.numbers, 1);
        assert_eq!(stats.booleans, 1);
        assert_eq!(stats.nulls, 1);
        assert_eq!(stats.keys["n"], 2);
    }

    #[test]
    fn aggregates_numbers_and_excludes_other_values() {
        let value = json!([{"n":10},{"n":20},{"n":null},{"n":"30"}]);
        let result = aggregate_array_field(&value, "n");
        assert_eq!(result.valid_count, 2);
        assert_eq!(result.excluded_count, 2);
        assert_eq!(result.sum, 30.0);
        assert_eq!(result.average, Some(15.0));
    }
}
