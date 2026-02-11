use crate::field::Field;

/// Object-safe trait for simulation engines.
/// Each engine owns its state and exposes a visualization field.
pub trait Engine {
    /// Advance the simulation by `iterations` steps.
    fn step(&mut self, iterations: usize);

    /// The visualization field: values in [0,1] representing the engine's
    /// current state mapped for display. How internal state maps to [0,1]
    /// is engine-specific.
    fn field(&self) -> &Field;

    fn width(&self) -> usize;
    fn height(&self) -> usize;
    fn name(&self) -> &str;

    /// Current engine parameters as JSON.
    fn params(&self) -> serde_json::Value;

    /// JSON schema describing adjustable parameters.
    fn param_schema(&self) -> serde_json::Value;

    /// Total steps executed since creation or last reset.
    fn step_count(&self) -> u64;
}
