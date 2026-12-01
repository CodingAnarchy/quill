//! The shape of a constrained answer, written into a local prompt (#1360).
//!
//! The decode loop only lets through tokens the schema allows, but the model
//! can't see that. Without the answer's shape in front of it, Qwen3 writes the
//! field names it guesses (`description` for `detail`, `type` for `kind`), the
//! constraint forces others, and on a long answer it loses its place and loops.
//! Raw JSON Schema didn't serve either: 8B read `"chapter":{"type":"string"},
//! "story_order"` as a key and its value and wrote `"chapter": "story_order"`.
//! So the prompt shows an outline of the answer itself, with a placeholder for
//! each value: `{"chapter": "<text>", "story_order": <integer>}`.

use serde_json::Value;

/// An outline of a value matching `schema`: objects with their keys (in the
/// schema's order, which `serde_json` keeps sorted), a list's item followed by
/// `…`, and a placeholder for each plain value.
pub(super) fn outline(schema: &Value) -> String {
    if let Some(options) = schema.get("enum").and_then(Value::as_array) {
        return options
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join(" or ");
    }
    match schema.get("type").and_then(Value::as_str) {
        Some("object") => {
            let fields = schema
                .get("properties")
                .and_then(Value::as_object)
                .map(|props| {
                    props
                        .iter()
                        .map(|(key, value)| format!("{}: {}", Value::from(key.as_str()), outline(value)))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            format!("{{{fields}}}")
        }
        Some("array") => {
            let item = schema.get("items").map_or_else(|| "<value>".to_string(), outline);
            format!("[{item}, …]")
        }
        Some("string") => "\"<text>\"".to_string(),
        Some("integer") => "<integer>".to_string(),
        Some("number") => "<number>".to_string(),
        Some("boolean") => "<true or false>".to_string(),
        Some("null") => "null".to_string(),
        _ => "<value>".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_object_lists_its_keys_with_placeholders() {
        let schema = json!({
            "type": "object",
            "properties": {
                "description": {"type": "string"},
                "chapter": {"type": "string"},
                "story_order": {"type": "integer"}
            }
        });
        assert_eq!(
            outline(&schema),
            r#"{"chapter": "<text>", "description": "<text>", "story_order": <integer>}"#
        );
    }

    #[test]
    fn a_list_shows_one_item_and_more() {
        let schema = json!({"type": "array", "items": {"type": "string"}});
        assert_eq!(outline(&schema), r#"["<text>", …]"#);
    }

    #[test]
    fn fixed_values_are_listed_as_choices() {
        let schema = json!({"enum": ["location", "age"]});
        assert_eq!(outline(&schema), r#""location" or "age""#);
    }

    #[test]
    fn the_continuity_answer_reads_as_its_own_shape() {
        let text = outline(&crate::ai::continuity::schema());
        assert!(text.starts_with(r#"{"events": [{"chapter": "<text>""#), "{text}");
        assert!(text.contains(r#""chapters": ["<text>", …]"#), "{text}");
        assert!(!text.contains("\"type\""), "no schema keywords: {text}");
    }
}
