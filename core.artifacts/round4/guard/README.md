# A failed guard cannot take the jump in its arm

In [the original loop](../../../rustviz-plugin/tests/inline/loop_lanes_a_temporary_ends_in_the_arms_that_all_leave.rs) the temporary `Option<String>` said on line 4 that its contents moved and that it was dropped. A storage end on the false side of `word.len() > 4` had the span of the final parenthesis of `break Some(word)`.

[The raw compiler trace](guard-path.json) follows the switch at the end of block 9. Its true successor moves the field of `Some` in block 10. The false successor retires the guard in block 11 and takes the real edge of the next pattern in block 6 to the drop in block 16. Line 4 now has the move. Line 5 has the drop.

The checker requires entry to a guarded arm before attributing its closing spans to a jump. When a direct transfer has no instruction, the real edge after selection and binding identifies its entrance. The same rule handles a transfer with and without braces.

- [Across 4,706 programs](jump-delta.json), 36 changed internally and 14 changed visibly. The comparison found 29 redundant jumps at cleanup and 11 additional entrances to `continue`. The count of dots rose by 5, line elements by 19, brackets by 2 and branch lines by 2. The arrow count stayed at 48,142.
- The 40 changed locations correspond to 38 distinct written transfers. For each I drew the original, a braced version and a version with a call inserted just before the transfer. [All 114 copies](guard-copies.json) had exactly one entrance for that transfer at the expected row. On every inserted version the call dominates the entrance in rustc’s real graph. The example programs were never run.
- [All 52 original conflicts](guard-ends.json) are accounted for. The comparison requiring unchanged evidence fails for two. The nested change altered the raw drop frequency for two fields of `iflet_tuple_pattern`. The guard change put the previously misplaced drop at `continue`. [The follow-up](../../tools/guard_ends.py) checks both changes against their separate compiler records. Across the 52, 35 are conditional scope ends, 15 concern distinct jumps, one concerns separate assignments and one is the rejected guard.

All 206 active plugin unit tests passed. Three helpers remain ignored. The 333 focused drawings, the main set, the 114 copies and [eight further functions](../../../rustviz-plugin/tests/rare/guard_exit_selection.rs) passed the nine drawing checks.
