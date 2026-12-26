# Copy of a reference, its target and an element

[The reference to a vector](view-3.png) can be copied. Neither the vector nor its String element can be taken through it. For [a slice of integers](view-4.png), the restriction applies to the whole slice and each element can be copied. [A shared reference to String](view-0.png) has the same move restriction on its target as a mutable reference.

## Which questions were missing

`drawing/explain.rs::header` chose between two independent rules. It treated a shared reference's prohibition on mutable access as the entire answer about `*r`. At the same time `checker/places.rs::describe` answered for an array or a slice directly, overlooking indexing after automatic dereference and the standard vector type. The question for each selected place is whether rustc lets a by-value use copy its value. The checker uses the typing environment of the body. It identifies the standard vector by compiler identity, so a local type named `Vec` takes no such rule.

The old header assertion explicitly required silence about a move behind a shared reference. Checking the claims already present missed both omissions. The independent experiment in note 166 exposed them with insertions through the pointer and the index. [header_targets.py](../../tools/header_targets.py) visits each header including those without claims and matches its compiler place to the raw inventory of reference and element types. It checks the typed rule, multiplicity and published item. A restriction from the parent on moving a field is separate. The tool does not cover overloaded dereferences of a user type or decide if every column is present.

## Every header before and after

| Pages | Headers | Missing move rule through a reference | Missing index rule | Changed headers |
| --- | ---: | ---: | ---: | ---: |
| [4,706 main](main/before.json) | 36,951 | 5,089 → 0 | 1,606 → 0 | [6,523](main/mark-pairs.json) |
| [73 extra](extra/before.json) | 615 | 43 → 0 | 19 → 0 | [62](extra/mark-pairs.json) |
| [Two controls](examples/before.json) | 64 | 29 → 0 | 9 → 0 | [33](examples/mark-pairs.json) |

The [main headers](main/after.json) need 7,404 restrictions behind references, 6,011 on mutable access through shared references and 1,785 on indexing. Both move restrictions apply on 286. [Extra](extra/after.json) and [controls](examples/after.json) are also clear. [316 mutations](planted.txt) in the controls were caught. These remove a real claim, give it the wrong place, repeat it or change just the displayed words. Use `header_targets.py DIR --plant` on the [two controls](controls) drawn with `pages.py --checks`.

[All 582,306 main marks](main/mark-pairs.json) were compared, including the same macro notice for `Foo::get`. 2,306 pages changed, entirely in headers. The before set uses the inventory build plus the 215 pages already redrawn for guard introductions. A first comparison showed 35 more marks with a new diagnostic flag `Guard.read_only = false`. I redrew those 25 files with the guard build as well. Every other mark is identical. [All 365,710 main sentences](main/hover-links.json) have their item links. The [73 extra pages](extra/hover-links.json) have 6,126 sentences.

## Why change an existing test

[The 394 rustc checks](target-probes.json) include all four fixtures of `every_shared_reference_header_forbids_reassignment_and_mutable_borrows`. At the precise declaration, taking `&*r` works and taking `*r` produces E0507, also for `self` in the trait implementation. The old expectation against any such restriction now requires exactly the approved sentence in each case. The method calls with interior mutability remain legal. Another test distinguishes the target and element rules in six bodies.

[The generator](../../tools/target_probes.py) checks the primary error on each inserted use. 278 were accepted, 60 gave E0508, 44 E0507 and 12 E0277. Ten trials initially expected E0507 for taking an array. Rustc reports E0508 even when the array itself is taken through a reference or vector index. Destructuring an owned array still works. [376 active library tests passed](test.log) with three ignored.
