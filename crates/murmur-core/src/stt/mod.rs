// File transcription uses this pure-Rust helper with every backend.
pub mod chunk;
mod code_dictation;
mod code_intent;
pub mod code_language;
mod code_layout;
mod code_mode;
mod code_templates;
pub mod engine;
mod intent_slots;
mod language_rules;
pub mod models;
pub mod postprocess;
#[cfg(any(
    feature = "parakeet",
    feature = "vad",
    feature = "help",
    feature = "wake"
))]
pub mod runtime;
mod spoken_numbers;
mod symbol_spacing;
