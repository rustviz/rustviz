//! Compiler-only transfer provenance. Track a single claimed source through
//! reaching definitions. Keep component positions (including constant slots)
//! separate. A reference formed from a value isn't the value itself.

