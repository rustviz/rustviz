//! Explore the product of the compiler CFG and a small, finite state per
//! observation. A visited state has the same possible suffixes. Keep walking
//! even after a counterexample until the path finishes. Returns and
//! returning tail calls count, as do targetless calls, ! tail
//! calls and noreturn asm (without AfterNormal). All terminators
//! that can unwind also finish at At, independently of the normal edge.
//! Infinite suffixes cannot witness either answer.
#[path = "fam1.rs"]
mod fam1;
#[path = "borrowing.rs"]
mod borrowing;
#[path = "relations.rs"]
mod relations;
#[path = "companions.rs"]
mod companions;
#[path = "places.rs"]
mod places;
#[path = "epochs.rs"]
mod epochs;
#[path = "staging.rs"]
mod staging;
#[path = "movement.rs"]
mod movement;
#[path = "endpoint.rs"]
mod endpoint;
#[path = "binding.rs"]
mod binding;
#[path = "owner.rs"]
mod owner;
#[path = "fam2a.rs"]
mod fam2a;
#[path = "fam2b.rs"]
mod fam2b;
#[path = "transfer_words.rs"]
mod transfer_words;

