//! Exercise both pure vocabularies without linking the compiler.
#[path = "../src/steps/answer.rs"]
pub mod answer;
#[path = "../src/steps/words.rs"]
mod words;
pub use words::*;
