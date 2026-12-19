//! What the wizard remembers between runs (launcher/ui/src/setup/progress.ts).
//! The daemon saves it as `setup.json` after every step and every answer
//! inside a step, so a restart halfway resumes where it stopped. The JSON is
//! the React build's, field for field: either build can resume the other's.

use std::collections::BTreeMap;

use launcher_core::protocol::{JellyfinServer, Place, SelfTestResult};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The steps in order, with their titles. "codeAsks" and "textSize" were
/// added on slint-rebuild (owner, 7 December 2026): what asks for the code
/// right after it is chosen, and the text size before the rest is read.
pub const STEPS: [(&str, &str); 11] = [
    ("welcome", "Welcome"),
    ("codeAsks", "What asks for the code"),
    ("textSize", "Text size"),
    ("system", "Check this PC"),
    ("input", "Test your buttons"),
    ("weather", "Weather"),
    ("apps", "Choose apps"),
    ("signIn", "Sign in"),
    ("look", "Choose a look"),
    ("startup", "Starting up"),
    ("finalCheck", "Final check"),
];

pub const DONE: &str = "done";
pub const SKIPPED: &str = "skipped";

pub fn index_of(step: &str) -> Option<usize> {
    STEPS.iter().position(|(id, _)| *id == step)
}

pub fn title_of(step: &str) -> &'static str {
    STEPS.iter().find(|(id, _)| *id == step).map(|(_, t)| *t).unwrap_or("")
}

/// 1 for the first step.
pub fn number_of(step: &str) -> usize {
    index_of(step).map_or(0, |i| i + 1)
}

pub fn next_step(step: &str) -> Option<&'static str> {
    index_of(step).and_then(|i| STEPS.get(i + 1)).map(|(id, _)| *id)
}

pub fn previous_step(step: &str) -> Option<&'static str> {
    index_of(step).and_then(|i| i.checked_sub(1)).map(|i| STEPS[i].0)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LookChoice {
    pub shell: String,
    pub text_scale: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StartupChoice {
    pub autolaunch: Option<bool>,
    pub sign_in_helper_opened: bool,
    pub tv_account_opened: bool,
}

/// `SetupProgress` (schema 1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Progress {
    pub schema: u32,
    pub current: String,
    /// step -> "done" | "skipped"
    pub steps: BTreeMap<String, String>,
    pub admin_code_set: bool,
    /// component id -> "present" | "installed" | "skipped" | "failed"
    pub components: BTreeMap<String, String>,
    /// device id -> button -> "ok" | "remapped" | "skipped"
    pub input: BTreeMap<String, BTreeMap<String, String>>,
    pub input_maps: BTreeMap<String, BTreeMap<String, String>>,
    pub weather: Option<Place>,
    /// App ids of the starter apps that were added.
    pub apps: Vec<String>,
    pub add_own: bool,
    pub jellyfin: Option<JellyfinServer>,
    /// app id -> "ok" | "notKept" | "skipped"
    pub sign_in: BTreeMap<String, String>,
    pub look: Option<LookChoice>,
    pub startup: StartupChoice,
    pub self_test: BTreeMap<String, SelfTestResult>,
    pub finished_at: Option<String>,
    /// Anything a later version saved, kept as it is.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Progress {
    fn default() -> Progress {
        Progress {
            schema: 1,
            current: STEPS[0].0.into(),
            steps: BTreeMap::new(),
            admin_code_set: false,
            components: BTreeMap::new(),
            input: BTreeMap::new(),
            input_maps: BTreeMap::new(),
            weather: None,
            apps: Vec::new(),
            add_own: false,
            jellyfin: None,
            sign_in: BTreeMap::new(),
            look: None,
            startup: StartupChoice::default(),
            self_test: BTreeMap::new(),
            finished_at: None,
            extra: Map::new(),
        }
    }
}

impl Progress {
    /// Accepts whatever was saved, filling gaps from an empty record
    /// (`readProgress`): anything unreadable starts again.
    pub fn read(saved: &Value) -> Progress {
        if saved.get("schema").and_then(Value::as_u64) != Some(1) {
            return Progress::default();
        }
        let mut p: Progress = serde_json::from_value(saved.clone()).unwrap_or_default();
        if index_of(&p.current).is_none() {
            p.current = STEPS[0].0.into();
        }
        p
    }

    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }

    pub fn step_state(&self, step: &str) -> Option<&str> {
        self.steps.get(step).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_react_record_and_keeps_unknown_fields() {
        let saved = serde_json::json!({
            "schema": 1, "current": "weather", "steps": {"welcome": "done"}, "adminCodeSet": true,
            "components": {}, "input": {}, "inputMaps": {}, "weather": null, "apps": ["stremio"],
            "addOwn": false, "jellyfin": null, "signIn": {}, "look": null,
            "startup": {"autolaunch": null}, "selfTest": {}, "finishedAt": null, "later": 3
        });
        let p = Progress::read(&saved);
        assert_eq!(p.current, "weather");
        assert!(p.admin_code_set);
        assert_eq!(p.apps, vec!["stremio".to_string()]);
        assert!(!p.startup.sign_in_helper_opened);
        let back = p.to_json();
        assert_eq!(back["later"], 3);
        assert_eq!(back["weather"], Value::Null);
        assert_eq!(back["startup"]["signInHelperOpened"], false);
    }

    #[test]
    fn anything_else_starts_again() {
        assert_eq!(Progress::read(&Value::Null), Progress::default());
        assert_eq!(Progress::read(&serde_json::json!({"schema": 2})), Progress::default());
        let p = Progress::read(&serde_json::json!({"schema": 1, "current": "nowhere"}));
        assert_eq!(p.current, "welcome");
    }

    #[test]
    fn steps_in_order() {
        assert_eq!(next_step("welcome"), Some("codeAsks"));
        assert_eq!(next_step("codeAsks"), Some("textSize"));
        assert_eq!(next_step("textSize"), Some("system"));
        assert_eq!(next_step("finalCheck"), None);
        assert_eq!(previous_step("welcome"), None);
        assert_eq!(number_of("finalCheck"), 11);
    }
}
