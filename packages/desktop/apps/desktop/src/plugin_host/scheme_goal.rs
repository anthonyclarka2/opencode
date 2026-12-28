//! The native Goal preview publishes one immutable presentation table before windows open.
//! The bundled procedure has no host callbacks and never sees a session or its objective.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use steel::steel_vm::engine::Engine;

const SOURCE: &str = include_str!("../../../../plugins/goal/presentation.scm");
static VIEWS: OnceLock<Value> = OnceLock::new();

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Views {
    active: View,
    paused: View,
    complete: View,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct View {
    label: String,
    status: String,
    icon: String,
    tone: String,
    color: String,
    actions: Vec<Action>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Action {
    action: Command,
    label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    variant: Option<Variant>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Command {
    Pause,
    Resume,
    Clear,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Variant {
    Danger,
}

pub(crate) fn initialize() {
    if std::env::var("OPENCODE_RUNE_SCHEME_GOAL").as_deref() != Ok("1") {
        return;
    }
    match load() {
        Ok(views) => {
            if VIEWS.set(views).is_ok() {
                eprintln!("Goal presentation: Scheme");
            }
        }
        Err(error) => eprintln!("Could not load the Scheme goal presentation: {error}"),
    }
}

pub(crate) fn views() -> Option<&'static Value> {
    VIEWS.get()
}

fn load() -> Result<Value, Box<dyn std::error::Error>> {
    let mut engine = Engine::new_sandboxed();
    let result = engine
        .run(SOURCE)?
        .pop()
        .ok_or("Scheme goal presentation returned no value")?;
    let views: Views = serde_json::from_value(result.try_into()?)?;
    Ok(serde_json::to_value(views)?)
}
