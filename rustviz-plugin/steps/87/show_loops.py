"""Make the page with plain loops and a while for comparison."""
from pathlib import Path
from runpy import run_path
import sys

here = Path(__file__).resolve().parent
title = "What changes on the next iteration?"
heading = "Two loops the compiler rejects"
summary = ("The left arrow leads to the start of the next iteration. "
           "A loop without a break has no way to the end of the function. "
           "Only names local to its body go out of scope at that brace.")

examples = [
    ("plain_loop", "A loop without an exit",
     "Compare moving book above line 6 with moving it inside the loop. At line 42, what keeps the borrow going?"),
    ("other_bodies", "Choices and borrows",
     "Select a path at line 20. Which assignment replaces an old book? At line 52, see what adding a read of p would change."),
    ("line_breaks", "Writing the same loop in different ways",
     "Look at the body that ends on line 14. A semicolon on a later line makes no new place to use a value."),
    ("every_iteration", "Moving before or inside a loop",
     "Compare the move before line 55 with the assignment on line 69. Does the move belong to an earlier iteration?"),
    ("a_new_book", "Replacing a book",
     "Point at the dots for book on lines 14 and 23. Why does the assignment on line 23 sometimes have no old book to drop?"),
    ("while_examples", "A while for comparison",
     "Find the empty while on line 19. Its test can let the function finish, even without a single iteration."),
]

rejected = [
    ("cannot_repeat", 2, [
        ("E0382", "The move leaves no book for the next iteration."),
        ("E0506", "Rust checks a path back to read(r). That keeps book borrowed at the assignment."),
    ]),
]

show = run_path(str(here.parent / "loop_page.py"))["show"]
show(here, Path(sys.argv[1]), title, heading, summary, examples, rejected)
