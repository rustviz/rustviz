| group | tried | rustc accepts | ok | slow | broken-svg | left-out |
|---|---|---|---|---|---|---|
| Rust by Example | 255 | 233 | 233 | 0 | 0 | 0 |
| Rust Reference | 605 | 527 | 527 | 0 | 0 | 0 |
| Rustlings solutions | 95 | 94 | 94 | 0 | 0 | 0 |
| std docs | 1423 | 1365 | 1365 | 0 | 0 | 0 |
| alloc docs | 898 | 894 | 894 | 0 | 0 | 0 |
| core docs | 3423 | 3375 | 3375 | 0 | 0 | 0 |
| rustc tests/ui | 14692 | 5746 | 5741 | 2 | 2 | 1 |
| rustc tests/ui with #![feature] | 4618 | 1700 | 1700 | 0 | 0 | 0 |
| all | 26009 | 13934 | 13929 | 2 | 2 | 1 |

Causes, most programs first:

- 2 broken-svg: timeline_panel: not well-formed (invalid token): line N, column N (e.g. ui/parser/raw/raw-string-literals.rs)
- 2 slow: (no message) (e.g. ui/drop/or-pattern-drop-order.rs)
- 1 left-out: note: RustViz couldn't draw this function: `_`. Please report it at https://github.com/rustviz/rustviz/issues. | note: RustViz couldn't draw this function: `_`. Please report it at https://github.com/ (e.g. ui/async-await/argument-patterns.rs)

Drawn with no caption, warning or note: 2543 (a program with nothing to explain, or a gap)
13933 programs, 1 the tool failed on; 174 constructs: 158 drawn, 0 impossible, 16 missing; 470 of 900 pairs drawn
missing: expr Err 
missing: pat Err 
missing: ty Err 
missing: mir-statement SetDiscriminant 
missing: mir-statement Retag 
missing: mir-statement Coverage 
missing: mir-statement Intrinsic 
missing: mir-statement ConstEvalCounter 
missing: mir-statement Nop 
missing: mir-intrinsic Assume 
missing: mir-intrinsic CopyNonOverlapping 
missing: mir-terminator UnwindTerminate 
missing: mir-rvalue CopyForDeref 
missing: mir-cast Subtype 
missing: mir-aggregate RawPtr 
missing: mir-operand RuntimeChecks 
