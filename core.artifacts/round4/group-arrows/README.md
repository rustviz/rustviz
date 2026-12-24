# Repeated transfers between two dots

The second step in [the plan](../../../rustviz-plugin/src/drawing/plan.rs) now keeps a vector of paths in the same order as the reasons. Each operand can be followed through all stores on the way to the other endpoint. The decision to draw one arrow requires the same two resolved dots and the same direction, both full places, move or copy, span including hygiene, arm path, jump, incoming edge, case and certainty. A simultaneous loan retains its own identity. Arrows that give a value to a call still have the call itself as an endpoint.

[The small pattern](../../../rustviz-plugin/tests/rare/nested_guard_bindings.rs) has two possible sources per name. The test checks all 16 moves, the four pairs of source and destination places and the full path of each move. [The larger example](../../outside/arrows/README.md) now renders within the original limit. [The comparison](../../tools/arrow_visits.py) uses a multiset, so doubling an event also fails.

Two changes to the words accompany this pass. Kind 11 uses “assigns to” following the [source check](../closure-rights/README.md). Initial capitalization now applies to the individual slot. The two identifiers `the` and `what` keep their spelling at the start of a sentence.
