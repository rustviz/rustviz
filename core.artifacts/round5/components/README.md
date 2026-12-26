# The call supplies one part of the result

On `let p = (s.len(), s)`, the [short underline](seen-0.png) now says “len copies a usize into the new tuple.” The [longer underline](seen-2.png) still says “p is assigned a tuple.” [Returning Some](seen-1.png), [a move next to a copy](seen-3.png) and [the second of two identical calls](seen-4.png) use the same distinction. This is reader 03 and decisions 141 and 153.

## What got through

`store` already knew the call's type and that it supplied a component. It used that information only for moves. For copies it asked for a receipt on the destination of the whole construction. The arrow acquired the container's noun and the receiving dot gained an extra span for one operand.

The question is which value the call supplies before the enclosing store. The call's own method and noun now reach the component receipt for either method. Both the dot and the return planner consult one predicate for separating those receipts. Direct destinations, including fields extracted before the value reaches the binding, keep their existing treatment.

## How far the decision reaches

On 5045138e3 I started with 2,655 Copy and 12,026 Move call arrows. A first pass missed scratch reborrows, including `trim()`. Adding them gave 143 candidate copies on 105 pages. The trial changed 129 on 100 pages. In the other 14 the operand really did arrive alone, for example through `let (pa,pb) = (…)`. The refined count follows the read out of the aggregate. 100 of the 129 wrong receipts described a return and 29 described the whole binding. The same check found 1,575 move components on 834 pages, all already using their producer.

`call_components.py` uses raw rustc call-result slots, reads and aggregate writes. For chains it uses the exported input sequence and requires a real local linking each write to the next read. It sets aside named projections, results extracted again, and one disconnected candidate sequence. This checks existing call arrows. It cannot establish that the drawing made every arrow it should have made. For nested values the named aggregate is the enclosing value reaching the arrow's destination.

The destination and producer checks described by the reader could pass the old page. They looked at the type of the receiver or started with an arrow already saying “the new”. `component_links.py` takes the earlier list of questions. It checks each call site and spelling, the verb, noun, destination, selected interval, full text, item with its heading, and a separate final receipt. All 129 failed before and all 129 pass now, plus two in the extra set and 14 in [the controls](controls/component.rs). It rejects 1,161 single field changes to the 129 comparison records. The method spellings and article check cover these cases. `hover_links.py` also found zero broken links in the entire redraw.

The [complete comparison](main/mark-pairs.json) changed 129 copy arrows, the evidence of their 129 function signs and 28 receiving dots. All 582,306 marks paired. Main had 4,705 pages and the previous macro notice, extra 74 pages. [Compiler trials](component-probes.json) split each call into a typed ingredient and its construction, then tried reusing either one or assigning the call to a wrong type. 96 accepted, 96 refused at the insertion. The first test script matched an earlier use of `whole`. Giving that use different syntax made the insertion unique. [386 active unit tests passed](test.log), three ignored.

Run `component_probes.py OUT` under the build wrapper. On each `pages.py --checks` directory run `call_components.py DIR`, then `component_links.py BEFORE BEFORE AFTER` and `mark_pairs.py BEFORE AFTER AFTER`. The compressed comparisons include the actual old and new reasons, labels and pieces.
