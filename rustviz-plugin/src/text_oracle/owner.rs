//! Reuse a forward must-initialization analysis across adjacent ownership
//! spans. This shortcut can only prove Yes. Leave conditional, cyclic,
//! ambiguous and negative results to the full product walk.

