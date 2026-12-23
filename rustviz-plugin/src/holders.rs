//! Input adapter for the independent text oracle. Never read DrawModel,
//! the renderer's loan table or its notion of reachable paths.
pub(crate) use operands::alias::Exposures;

#[path = "text_oracle/operands.rs"]
mod operands;
pub mod typed {
    include!("text_oracle/typed.rs");
}

