"""Make one offline page from the checked examples of leaving a loop."""
from pathlib import Path
from runpy import run_path
import sys

here = Path(__file__).resolve().parent
examples = [
    ("leaving", "Leaving with break",
     "Follow book from line 21. Where can the loop end? Compare the two arrows on the right with the return on the left."),
    ("books_at_break", "What gets dropped",
     "Look at the triangle for book at the first break. Select each arm of the if. When does book still own a String?"),
    ("borrow_and_leave", "Which use keeps a borrow alive?",
     "In use_after_leaving, point at the arrow back to the start. Which borrow can reach read after the loop?"),
    ("borrows_on_exit", "Writing on the way out",
     "Why can change borrow book mutably on line 13? Compare the moves on lines 84 and 94. When can book still own a String after the loop?"),
    ("leaving_with_a_book", "The first iteration",
     "Compare first_break and skip_only. When can the String passed to the function still be there at the end?"),
    ("after_a_break", "Which statements can be reached?",
     "Look at lines 9 and 16. Why is there no read of book or second arrow out of the loop? Compare the two reachable jumps in jump_after_a_match_arm."),
]
rejected = [
    ("missing_book", 2, [
        ("E0381", "The first test can let the while finish before book gets a value."),
        ("E0382", "The next iteration would move book again. Only one arm leaves the loop."),
    ]),
]
show = run_path(str(here.parent / "loop_page.py"))["show"]
show(here, Path(sys.argv[1]), "Where does a break lead?", "Why the compiler says no",
     "A right arrow starts at a break or at the test of a while. A left arrow goes back for another iteration. "
     "A solid triangle marks a drop every time that point is reached. A hollow one marks a drop on some ways there.",
     examples, rejected)
