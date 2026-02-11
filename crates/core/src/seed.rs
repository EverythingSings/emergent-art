use serde::{Deserialize, Serialize};

/// A reproducible specification for generating art.
/// Same seed = same art (given deterministic engines).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Seed {
    pub engine: String,
    pub width: usize,
    pub height: usize,
    pub params: serde_json::Value,
    pub steps: u64,
    pub random_seed: u64,
}

impl std::fmt::Display for Seed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", serde_json::to_string(self).unwrap_or_default())
    }
}
