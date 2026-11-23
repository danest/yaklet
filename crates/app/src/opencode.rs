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

/// The model a new OpenCode session should start on, by its setting's id,
/// if not the one it started on: nothing if OpenCode's config names one, as
/// the session starts on it already.
pub fn starting_model(folder: &Path, settings: &Settings) -> BTreeMap<String, String> {
    let Some(model) = settings.0.iter().find(|setting| setting.is_model()) else {
        return BTreeMap::new();
    };
    if names_a_model(folder) {
        return BTreeMap::new();
    }
    choose(model, &last_used().0).map_or_else(BTreeMap::new, |pick| {
        BTreeMap::from([(model.id.clone(), pick)])
    })
}

/// The effort OpenCode last used with each model, as `provider/model`.
pub fn efforts() -> BTreeMap<String, String> {
    last_used().1
}

/// For setting `id`, if it's OpenCode's effort, the one last used with
/// `model`, the model the session's on now.
pub fn effort_for(
    id: &str,
    model: Option<&String>,
    efforts: &BTreeMap<String, String>,
) -> Option<String> {
    (id == EFFORT)
        .then(|| model.and_then(|model| efforts.get(model)).cloned())
        .flatten()
}

/// The model to start on: the latest of `recent` it offers, or else one of
/// OpenCode's own free models.
fn choose(model: &Setting, recent: &[String]) -> Option<String> {
    recent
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
        })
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

/// Whether OpenCode's config names a model for work in `folder`, where
/// OpenCode 2.4 looks: the environment's, the system's, its own folder
/// (`OPENCODE_CONFIG_DIR`, or the XDG one), and a project's, in `folder`
/// or above it, unless project configs are off.
fn names_a_model(folder: &Path) -> bool {
    if std::env::var("OPENCODE_CONFIG_CONTENT").is_ok_and(|text| has_model(&text)) {
        return true;
    }
    let names = ["opencode.json", "opencode.jsonc"];
    let mut files: Vec<PathBuf> = std::env::var_os("OPENCODE_CONFIG")
        .map(|file| folder.join(file))
        .into_iter()
        .collect();
    let system = PathBuf::from("/Library/Application Support/opencode");
    let own = std::env::var_os("OPENCODE_CONFIG_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| xdg("XDG_CONFIG_HOME", ".config").join("opencode"));
    for dir in [system, own] {
        files.extend(names.map(|name| dir.join(name)));
    }
    if std::env::var_os("OPENCODE_DISABLE_PROJECT_CONFIG").is_none() {
        for dir in folder.ancestors() {
            files.extend(names.map(|name| dir.join(name)));
            files.extend(names.map(|name| dir.join(".opencode").join(name)));
        }
    }
    files
        .iter()
        .any(|file| std::fs::read_to_string(file).is_ok_and(|text| has_model(&text)))
}

/// Whether a config, as JSON with comments, names a model OpenCode would
/// use: its own, or its default agent's ("build" unless it says).
fn has_model(text: &str) -> bool {
    let Ok(config) = serde_json::from_str::<Value>(&plain_json(text)) else {
        return false;
    };
    let agent = config["default_agent"].as_str().unwrap_or("build");
    is_model(&config["model"]) || is_model(&config["agent"][agent]["model"])
}

/// Whether a config's `model` names one: as `provider/model`, or as an
/// object with both.
fn is_model(model: &Value) -> bool {
    match model {
        Value::String(model) => model
            .split_once('/')
            .is_some_and(|(provider, id)| !provider.trim().is_empty() && !id.trim().is_empty()),
        Value::Object(_) => model["providerID"].is_string() && model["model"].is_string(),
        _ => false,
    }
}

/// JSON with comments and trailing commas, as plain JSON.
fn plain_json(text: &str) -> String {
    without_trailing_commas(&without_comments(text.trim_start_matches('\u{feff}')))
}

/// `text` without its comments.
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
        assert_eq!(
            choose(&model, &recent).as_deref(),
            Some("opencode/glm-5.3-flash-free")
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
            choose(&model, &[]).as_deref(),
            Some("opencode/deepseek-v4.1-flash-free")
        );
        assert_eq!(choose(&models(&["openrouter/a"]), &[]), None);
    }

    #[test]
    fn the_effort_is_the_one_last_used_with_the_model_its_on() {
        let efforts = values(&[("nvidia/b", "high"), ("opencode/c", "max")]);
        let on = |model: &str| effort_for("effort", Some(&model.to_string()), &efforts);
        assert_eq!(on("nvidia/b").as_deref(), Some("high"));
        assert_eq!(on("opencode/c").as_deref(), Some("max"));
        assert_eq!(on("openrouter/a"), None);
        assert_eq!(
            effort_for("mode", Some(&"nvidia/b".to_string()), &efforts),
            None
        );
    }

    #[test]
    fn configs_are_read_as_opencode_reads_them() {
        assert!(has_model(
            "{\n  // the default\n  \"model\": \"opencode/x\", /* why */\n}\n"
        ));
        assert!(!has_model(
            "{ \"$schema\": \"https://opencode.ai/config.json\" }"
        ));
        assert!(!has_model("{ \"model\": \"\" }"));
        assert!(has_model(
            "{ \"url\": \"https://a//b\", \"model\": \"a/b\", }"
        ));
        // As an object, too.
        assert!(has_model(
            "{ \"model\": { \"providerID\": \"anthropic\", \"model\": \"claude\" } }"
        ));
        // Not one OpenCode would use.
        assert!(!has_model("{ \"model\": \"gpt-4\" }"));
        // OpenCode throws out a config with a raw tab in a string.
        assert!(!has_model("{ \"cmd\": \"a\tb\", \"model\": \"a/b\" }"));
        // It skips a byte-order mark.
        assert!(has_model("\u{feff}{ \"model\": \"a/b\" }"));
        // The default agent's model counts, another agent's doesn't.
        assert!(has_model(
            "{ \"agent\": { \"build\": { \"model\": \"a/b\" } } }"
        ));
        assert!(!has_model(
            "{ \"agent\": { \"plan\": { \"model\": \"a/b\" } } }"
        ));
        assert!(has_model(
            "{ \"default_agent\": \"plan\", \"agent\": { \"plan\": { \"model\": \"a/b\" } } }"
        ));
    }
}
