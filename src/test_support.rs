//! Read-only test fixtures; production loading remains uncached.
use crate::model::value::Value;
use crate::{engine::Engine, model::migrate};
use std::sync::OnceLock;

pub(crate) fn engine() -> &'static Engine {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    ENGINE.get_or_init(|| Engine::load().expect("load test grammar"))
}

/// Load a complete historical fixture reading at its frozen schema boundary.
pub(crate) fn fixture_abilities(source: &Value) -> Value {
    migrate::legacy_abilities(source).unwrap_or_else(|_| source.clone())
}

/// Shared clause examples contain ability lists saved under several schema versions.
pub(crate) fn shared_clauses(source: &str) -> Vec<Value> {
    let mut cases: Vec<Value> = serde_json::from_str(source).unwrap();
    for case in &mut cases {
        for key in ["expected", "additional_expected"] {
            if let Some(reading) = case.get_mut(key) {
                *reading = fixture_abilities(reading);
            }
        }
    }
    cases
}
