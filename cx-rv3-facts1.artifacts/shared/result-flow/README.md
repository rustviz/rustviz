# Call result lookup for the Links reader

Run at the repository root. Use the CP65 scripts or your equivalent CP64 snapshot. A is the artifacts directory containing observe_case.py. Use the matching checked-out viewer, or supply its path explicitly.

```sh
export TMPDIR="$RUNDIR/tmp" PYTHONDONTWRITEBYTECODE=1 PYTHONPATH="$A:$RUNDIR/prior"
Z="$A/shared/result-flow"
for set in v64b generated-v64b
do
    JOBS=4 python3 "$Z/result_flow.py" "$set" --viewer rustviz-lib/src/helpers.js --sites "$Z/sites.tsv" >"$RUNDIR/big/$set-check-flow.jsonl"
done
```

The tag names a frozen render under RUNDIR/big, including the corresponding hit directory, HIR logs and normal inputs for observe_case.py. Omit --sites to enumerate chains in the whole set. sites.tsv contains program path with .rs, body, inner MIR block and terminator index. It is a test list selected by the CP65 product diagnostic. Never use that list, its labels or the producer audit as premises for a ledger claim.

lookup(b) yields dictionaries for a rv3_observe.Body. consumer(b, inner) takes a rv3_calls.Call, requires a unique temporary use and a normal return to the block of the outer call, then returns the outer Call, its one-based operand ordinal and a Boolean for reborrowing. Checks include the Ref stage and inferred region for a shared reborrow. For a by-value transfer the move consumes the result place. The CLI emits one JSON object per lookup. index identifies the inner CallResult, inputs maps inner ordinals to events, adjustment is empty or [Borrow, Assignment], move is the outer operand event, consumer is its MIR location and outer_index is the outer CallResult. Event indices use Body's inventory. Read both HIR tuples and the exact outer argument. Implicit deref shares the method application with its consumer. The written method name alone cannot separate the calls.

Lookup is candidate generation. It gives no credit and does not check every condition, no competing site on that pointer, the binding, exact designation of the formal, ownership words or sentence order. Prove those independently. The TSV includes 81 raw-order candidates in 78 programs. Both CP64 and CP65 produce the same 5 primary and 76 generated chains, with 62 shared reborrows and 19 direct moves. Actual CP65 browser readings are reversed for 5 primary and 68 generated. The other 8 are useful controls. The CP66 product will change the bad ordering. Example edition2024/rv3_1969_00016.rs b19 L44 #209 returns _59 from longest with inputs #210 and #211. #215 and #218 reborrow it as _58 and #220 moves _58 into holder. L58 #377 passes its result by value to take_gen. The guarded deref in match_guard_temporary_1167.rs b5 L26 is a distinct case.
