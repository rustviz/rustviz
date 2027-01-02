"""Make the page with plain loops and a while for comparison."""
from pathlib import Path
from runpy import run_path
import sys

here = Path(__file__).resolve().parent
title = "Which use keeps the borrow alive?"
heading = "Two loops the compiler rejects"
summary = ("The left arrow leads to the test of a while or the start of a loop. "
           "A while can finish before its body runs even once. "
           "A plain loop in these examples has no way out.")

examples = [
    ("the_next_use", "Which use comes next?",
     "In b’s column, point at the arrow on the left of the loop on line 8. Then compare the arrows for book on lines 17 and 24."),
    ("same_line", "Two uses on one line",
     "The two calls on line 7 are in different branches. Compare them with the test and the call on line 13. Which uses are certain?"),
    ("borrow_in_while", "Borrows across a while",
     "Compare the left arrows for b at lines 7 and 15. Which later use keeps b borrowed?"),
    ("where_the_use_is", "Moving a value again",
     "Look just below lines 6, 63 and 70. Which line needs the value? What would happen if you moved it before the closing brace on line 76?"),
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
        ("E0506", "The next call to read needs r, so book stays borrowed at the assignment."),
    ]),
]

show = run_path(str(here.parent / "loop_page.py"))["show"]
show(here, Path(sys.argv[1]), title, heading, summary, examples, rejected)
