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
