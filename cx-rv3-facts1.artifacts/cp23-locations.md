
Retained rows with an alternate source location or a captured column

| Rule | Book | Corpus | Combinations |
|---|---:|---:|---:|
| Closure field • closure destructor with one owned capture | 2 | 18 | 0 |
| Closure field • end of formatting borrow of capture | 2 | 17 | 0 |
| Closure field • formatting borrow of capture | 2 | 23 | 0 |
| Closure field • return from owned capture | 2 | 86 | 0 |
| Closure field • write through mutable capture | 6 | 24 | 8 |
| assembled caller result, all required slots • related instruction | 1 | 1 | 0 |
| borrow ends at exact NLL edge • call completion | 1 | 35 | 0 |
| call result placed in aggregate slot 0 • span of grouped operation or desugared span | 1 | 3 | 0 |
| call result placed in aggregate slot 1 • span of grouped operation or desugared span | 3 | 3 | 0 |
| call result placed in aggregate slot 2 • span of grouped operation or desugared span | 3 | 2 | 0 |
| copy between named places • end of let-else pattern | 0 | 15 | 1 |
| destructor on cleanup from explicit panic • related instruction | 2 | 66 | 8 |
| drop no runtime destructor • span of grouped operation or desugared span | 0 | 7 | 3 |
| drop parts with flag • return on this departure | 0 | 9 | 3 |
| drop parts with flag • span of grouped operation or desugared span | 0 | 0 | 2 |
| drop parts • failed let-else | 0 | 2 | 0 |
| drop parts • return on this departure | 0 | 46 | 12 |
| drop parts • span of grouped operation or desugared span | 0 | 2 | 0 |
| drop whole with flag • return on this departure | 0 | 100 | 2 |
| drop whole with flag • span of grouped operation or desugared span | 0 | 16 | 0 |
| drop whole • failed let-else | 0 | 6 | 2 |
| drop whole • return on this departure | 0 | 1264 | 40 |
| drop whole • span of grouped operation or desugared span | 4 | 346 | 6 |
| end on selected arm or loop exit • for loop exit | 4 | 64 | 7 |
| end on selected arm or loop exit • match arm entry | 2 | 31 | 2 |
| field copied by struct update • completed struct update | 1 | 1 | 0 |
| field moved by struct update • completed struct update | 1 | 2 | 0 |
| lexical end on each arrival • return ending storage | 6 | 749 | 27 |
| lexical end on each arrival • span of grouped operation or desugared span | 15 | 399 | 27 |
| move passed in call slot 1 • span of grouped operation or desugared span | 0 | 1 | 0 |
| new contents from transfer • end of let-else pattern | 1 | 29 | 8 |
| new contents of binding • completion of aggregate initializer | 7 | 31 | 6 |
| parameter at declaration • parameter pattern | 50 | 4769 | 426 |
| parameter endpoint at selected return • return selected by last access | 2 | 2 | 0 |
| pattern reference through borrowed scrutinee • related instruction | 2 | 10 | 0 |
| pattern selects field of returned variant • span of grouped operation or desugared span | 0 | 2 | 0 |
| slice borrow to method return • call completion | 1 | 0 | 0 |
| temporary result reaches argument 1 • call target token | 4 | 4 | 0 |
| transfer and source no longer usable • end of let-else pattern | 1 | 13 | 4 |
| transfer to selected return slot • span of grouped operation or desugared span | 2 | 2 | 0 |

Status changes

| Rule | Book | Corpus | Combinations |
|---|---:|---:|---:|
| C8 → missing • inner autoref of scratch reference | 0 | 94 | 13 |
| C8 → missing • inner autoref storage | 0 | 89 | 13 |
| stated → missing • NLL end at normal method return | 0 | 0 | 2 |
| stated → missing • borrow ends at exact NLL edge | 0 | 116 | 0 |
| stated → missing • call result supplied to caller | 0 | 2 | 0 |
| stated → missing • constant initial reference observed in immutable static at use | 1 | 4 | 0 |
| stated → missing • copy passed in call slot 1 | 0 | 3 | 0 |
| stated → missing • copy passed in call slot 2 | 0 | 3 | 0 |
| stated → missing • deferred binding at end of initializer | 0 | 2 | 0 |
| stated → missing • direct use ends on this switch target | 0 | 8 | 4 |
| stated → missing • drop parts | 0 | 4 | 0 |
| stated → missing • drop parts with flag | 0 | 4 | 0 |
| stated → missing • drop whole | 0 | 188 | 36 |
| stated → missing • drop whole with flag | 0 | 10 | 0 |
| stated → missing • end on selected arm or loop exit | 0 | 6 | 0 |
| stated → missing • formatting borrow of exact place | 0 | 2 | 0 |
| stated → missing • last access to parameter value | 0 | 4 | 0 |
| stated → missing • last direct use of current reference | 0 | 28 | 0 |
| stated → missing • lexical end on each arrival | 0 | 310 | 29 |
| stated → missing • move passed in call slot 1 | 0 | 6 | 0 |
| stated → missing • reference adjusted for argument 1 | 0 | 44 | 0 |
| stated → missing • reference passed as receiver | 0 | 6 | 6 |
| stated → missing • return to declared destination | 0 | 7 | 0 |
| stated → missing • staged String explicitly received by updated place | 0 | 12 | 0 |
| stated → missing • temporary result reaches argument 1 | 0 | 20 | 8 |
| stated → missing • temporary result reaches argument 2 | 0 | 10 | 0 |
