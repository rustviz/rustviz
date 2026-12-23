//! Move paths for a single observed binding. Bits are leaves of a
//! complete tuple, fixed array or local struct layout. A subtree we do not
//! decompose is atomic: moving a part loses the entire leaf, writing
//! only a part cannot reestablish it. Never mix masks at a join.

