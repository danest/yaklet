//! OpenCode's own choice of model, which its ACP mode doesn't make.
//!
//! OpenCode's terminal app starts on the model its config names, or else on
//! the one used last (its `model.json`, in its state folder), at the effort
//! last used with it. `opencode acp` reads only the config, and with none
//! there takes whichever model it lists first, which can be any provider's.
//! So yaklet does as the terminal app does, for an agent whose owner hasn't
//! chosen; with nothing used before, it takes one of OpenCode's own free
//! models rather than whichever is listed first.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::acp::{Setting, Settings};

/// OpenCode's id for how hard a model thinks, which it calls a variant.
const EFFORT: &str = "effort";
/// The models of OpenCode's own provider, which has free ones.
const OWN_PROVIDER: &str = "opencode/";

/// What a new OpenCode session should start on, by setting, where that
/// isn't what it started on: nothing if OpenCode's config names a model, as
/// the session starts on it already.
pub fn defaults(
    folder: &Path,
    settings: &Settings,
    chosen: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let Some(model) = settings.0.iter().find(|setting| setting.is_model()) else {
        return BTreeMap::new();
    };
    if names_a_model(folder) {
        return BTreeMap::new();
    }
    let (recent, efforts) = last_used();
    choose(model, &recent, &efforts, chosen)
}

/// The model to start on: the latest of `recent` it offers, or else one of
/// OpenCode's own free models; and the effort last used with the model it
/// will be on, whether that or one its owner chose.
fn choose(
    model: &Setting,
    recent: &[String],
    efforts: &BTreeMap<String, String>,
    chosen: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut wanted = BTreeMap::new();
    let pick = recent
        .iter()
        .find(|value| model.offers(value))
        .cloned()
        .or_else(|| {
            model
                .values
                .iter()
                .find(|offered| {
                    offered.value.starts_with(OWN_PROVIDER) && offered.value.ends_with("-free")
                })
                .map(|offered| offered.value.clone())
        });
    if let Some(pick) = &pick {
        wanted.insert(model.id.clone(), pick.clone());
    }
    let on = chosen
        .get(&model.id)
        .filter(|value| model.offers(value))
        .or(pick.as_ref());
    if let Some(effort) = on.and_then(|on| efforts.get(on)) {
        wanted.insert(EFFORT.to_string(), effort.clone());
    }
    wanted
}

/// The models OpenCode used last, latest first, as `provider/model`, and
/// the effort last used with each.
fn last_used() -> (Vec<String>, BTreeMap<String, String>) {
    let file = xdg("XDG_STATE_HOME", ".local/state").join("opencode/model.json");
    let Some(state) = std::fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
    else {
        return Default::default();
    };
    let recent = state["recent"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|model| {
            Some(format!(
                "{}/{}",
                model["providerID"].as_str()?,
                model["modelID"].as_str()?
            ))
        })
        .collect();
    let efforts = state["variant"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(model, effort)| Some((model.clone(), effort.as_str()?.to_string())))
        .collect();
    (recent, efforts)
}

/// Whether OpenCode's config names a model for work in `folder`: from the
/// environment, its own folder, or a project's, in `folder` or above it.
fn names_a_model(folder: &Path) -> bool {
    if std::env::var("OPENCODE_CONFIG_CONTENT").is_ok_and(|text| has_model(&text)) {
        return true;
    }
    let mut files: Vec<PathBuf> = std::env::var_os("OPENCODE_CONFIG")
        .map(PathBuf::from)
        .into_iter()
        .collect();
    let own = xdg("XDG_CONFIG_HOME", ".config").join("opencode");
    files.extend(["config.json", "opencode.json", "opencode.jsonc"].map(|name| own.join(name)));
    for dir in folder.ancestors() {
        for name in [
            "opencode.json",
            "opencode.jsonc",
            ".opencode/opencode.json",
            ".opencode/opencode.jsonc",
        ] {
            files.push(dir.join(name));
        }
    }
    files
        .iter()
        .any(|file| std::fs::read_to_string(file).is_ok_and(|text| has_model(&text)))
}

/// Whether a config, as JSON with comments, names a model.
fn has_model(text: &str) -> bool {
    serde_json::from_str::<Value>(&plain_json(text))
        .ok()
        .and_then(|config| {
            config["model"]
                .as_str()
                .map(|model| !model.trim().is_empty())
        })
        .unwrap_or(false)
}

/// JSON with comments and trailing commas, as plain JSON.
fn plain_json(text: &str) -> String {
    without_trailing_commas(&without_comments(text))
}

/// `text` without its comments, and with tabs and line breaks written as
/// they are in a string escaped, which JSON doesn't allow but OpenCode
/// reads.
fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            match c {
                '\\' => {
                    out.push(c);
                    if let Some(escaped) = chars.next() {
                        out.push(escaped);
                    }
                }
                '"' => {
                    out.push(c);
                    in_string = false;
                }
                c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
                c => out.push(c),
            }
            continue;
        }
        match (c, chars.peek()) {
            ('/', Some('/')) => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut last = '\0';
                for c in chars.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
            }
            _ => {
                in_string = c == '"';
                out.push(c);
            }
        }
    }
    out
}

/// `json` without a comma that has only space before the `}` or `]` after
/// it.
fn without_trailing_commas(json: &str) -> String {
    let chars: Vec<char> = json.chars().collect();
    let mut out = String::with_capacity(json.len());
    let mut in_string = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_string {
            out.push(c);
            if c == '\\' {
                if let Some(&escaped) = chars.get(i + 1) {
                    out.push(escaped);
                }
                i += 1;
            } else if c == '"' {
                in_string = false;
            }
        } else if c == ',' {
            let next = chars[i + 1..].iter().find(|c| !c.is_whitespace());
            if !matches!(next, Some('}' | ']')) {
                out.push(c);
            }
        } else {
            in_string = c == '"';
            out.push(c);
        }
        i += 1;
    }
    out
}

/// One of the XDG folders OpenCode uses, on a Mac too: `var` if set, or
/// `fallback` under the home folder.
fn xdg(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join(fallback))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acp::SettingValue;

    fn models(values: &[&str]) -> Setting {
        Setting {
            id: "model".into(),
            name: "Model".into(),
            description: String::new(),
            category: "model".into(),
            current: values[0].into(),
            values: values
                .iter()
                .map(|value| SettingValue {
                    value: value.to_string(),
                    name: value.to_string(),
                    description: String::new(),
                    group: String::new(),
                })
                .collect(),
            legacy: false,
        }
    }

    fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn it_starts_on_the_model_used_last_that_is_offered() {
        let model = models(&[
            "openrouter/radixark/daisyrose-27b",
            "opencode/deepseek-v4.1-flash-free",
            "opencode/glm-5.3-flash-free",
        ]);
        let recent = [
            "opencode/gone".to_string(),
            "opencode/glm-5.3-flash-free".to_string(),
        ];
        let efforts = values(&[("opencode/glm-5.3-flash-free", "max")]);
        assert_eq!(
            choose(&model, &recent, &efforts, &BTreeMap::new()),
            values(&[("model", "opencode/glm-5.3-flash-free"), ("effort", "max")])
        );
    }

    #[test]
    fn with_none_used_it_starts_on_a_free_one_of_opencodes_own() {
        let model = models(&[
            "openrouter/radixark/daisyrose-27b",
            "opencode/big-pickle",
            "opencode/deepseek-v4.1-flash-free",
        ]);
        assert_eq!(
            choose(&model, &[], &BTreeMap::new(), &BTreeMap::new()),
            values(&[("model", "opencode/deepseek-v4.1-flash-free")])
        );
    }

    #[test]
    fn a_chosen_model_gets_the_effort_last_used_with_it() {
        let model = models(&["openrouter/a", "nvidia/b"]);
        let efforts = values(&[("nvidia/b", "high")]);
        assert_eq!(
            choose(&model, &[], &efforts, &values(&[("model", "nvidia/b")])),
            values(&[("effort", "high")])
        );
    }

    #[test]
    fn configs_are_read_with_their_comments() {
        assert!(has_model(
            "{\n  // the default\n  \"model\": \"opencode/x\", /* why */\n}\n"
        ));
        assert!(!has_model(
            "{ \"$schema\": \"https://opencode.ai/config.json\" }"
        ));
        assert!(!has_model(
            "{ \"agent\": { \"build\": { \"model\": \"a/b\" } } }"
        ));
        assert!(!has_model("{ \"model\": \"\" }"));
        assert!(has_model(
            "{ \"url\": \"https://a//b\", \"model\": \"a/b\", }"
        ));
        assert!(has_model("{ \"cmd\": \"a\tb\", \"model\": \"a/b\" }"));
    }
}
