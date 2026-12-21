//! Keep the writable or immutable view, its holder, and its actual
//! destination together. The original borrow or result stays visible.
use super::*;
use verify::converted_argument::{Conversion, View};

impl Conversion {
    pub(super) fn append(&self, explain: &mut String, brief: &mut String) {
        let kind = if self.mutable { "mutable" } else { IMMUTABLE };
        let view = match self.view {
            View::Slice => "slice",
            View::TraitObject => "trait-object",
        };
        let source = &self.source;
        let target = format!("{} in {}", self.parameter, self.callee);
        let words = if let Some(ty) = &self.written_type {
            // The as cast supplies the view being reborrowed. Any
            // subsequent lifetime adjustment keeps the same view.
            let article = if self.mutable { "a" } else { "an" };
            format!(
                "Rust converts {source} to a temporary {ty}. {target} receives {article} {kind} reborrow of it."
            )
        } else {
            format!("{source} becomes a temporary {kind} {view} reference. {target} receives it.")
        };
        let count = words.split_whitespace().count();
        if [explain.as_str(), brief.as_str()]
            .iter()
            .any(|s| s.split_whitespace().count() + count > 25)
        {
            return;
        }
        for text in [explain, brief] {
            if self.before_result {
                *text = format!("{words} {text}");
            } else {
                text.push(' ');
                text.push_str(&words);
            }
        }
    }
}
