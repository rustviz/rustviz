"""Read the verified panels of all the examples into one offline page."""
from pathlib import Path
from runpy import run_path
import sys

here = Path(__file__).resolve().parent
title = "Which use still needs this value?"
heading = "Thirteen loops the compiler rejects"
summary = 'Rust checks both ways through the test. At the closing brace, the arrow on the left goes back to the test. The arrow on the right shows the way out of the loop.'

examples = [
    ("build_a_pair", "Building a pair",
     "On line 13, follow the two arrows into pair. When does pair own a value? Compare the pair built inside the loop on line 21."),
    ("after_a_read", "Changing a borrowed value",
     "Look just below line 13. Can you read through r again? Then find take_a_ticket on line 53. What happens to ticket on the way out?"),
    ("move_an_address", "Moving a mutable reference",
     "On line 10, m gets the address in r. Why can the new borrow on line 12 prevent another use of m?"),
    ("another_visit", "Exchanging addresses",
     "Look at q just above line 12. Can you assign to q? Can you write through it? Follow r to see why the answers differ."),
    ("borrow_a_local", "Borrowing a local",
     "Look at the dot for book on line 9. Compare the one on line 80. Which book does Rust drop even when the body is skipped?"),
    ("borrow_again", "Borrowing through a reference",
     "Look at r just before and just after line 8. What makes it possible to use r on line 9?"),
    ("where_the_use_is", "Where is the next use?",
     "Try moving s just above line 7. Which line still needs it? Compare the same edit before lines 64 and 71."),
    ("borrow_in_while", "The next iteration",
     "Point at the left arrow in b’s column at line 10. Compare the arrow at line 17. Where does Rust still need r?"),
    ("borrow_across_iterations", "Two borrows at once",
     "Compare the order of look(p) and the assignment to r in the first two loops. Which one lets you change x?"),
    ("choices_in_while", "Choices and moves",
     "Try the lines above and below a choice. Select a fork to follow one arm. The answers to edits still cover every way to that line."),
    ("tests_in_while", "Using a value in the test",
     "Look at the last call to finish on line 29. That call consumes the book even when the body is skipped."),
    ("longer_borrows", "Adding one more read",
     "At line 7, see why a new read of p would affect the assignment to x. The assignment p = r connects their lifetimes."),
    ("borrow_kept_by_a_copy", "Keeping a copy",
     "At line 10, p still points to x. See what the borrow checker knows about y, even after the assignment to r on line 8."),
    ("many_addresses", "When there are too many cases",
     "Rust accepts this loop. The seven references can hold many combinations of addresses. RustViz reports when the drawing would exceed its limit."),
]

rejected = [
    ("read_after_a_change", 3, [
        ("E0502", "The final call to read keeps the immutable borrow of numbers alive while push needs a mutable borrow."),
        ("E0499", "On a later iteration prior can hold a mutable reference to second. The call to touch keeps that borrow alive across the new one."),
        ("E0382", "The last test takes the ticket. The assignment in the body cannot give it back on the way out."),
    ]),
    ("keep_a_local", 2, [
        ("E0505", "The call to read needs the borrow of book. Moving book before that call would take away the borrowed value."),
        ("E0597", "The next call to touch can use r after the local book has gone out of scope."),
    ]),
    ("borrow_lasts_too_long", 3, [
        ("E0506", "A later iteration can pass r to read. The assignment to b would change a borrowed value."),
        ("E0505 and E0382", "The next call to read keeps a borrowed, and the next call to take would need a again after the move."),
        ("E0597", "The local String goes out of scope before the next iteration can use its address."),
        ("E0506", "The call after the loop can still need the borrow of b."),
    ]),
    ("borrows_in_conflict", 2, [
        ("E0506", "The copy p keeps the borrow connected across the new assignment to r. Rust still treats x as borrowed."),
        ("E0506", "The next call to look needs r. Rust keeps x borrowed across the assignment."),
        ("E0502", "On a later iteration r can point to y. That prevents borrowing y mutably before look."),
        ("E0381", "The first call to look could read r before its first assignment."),
    ]),
]

show = run_path(str(here.parent / "loop_page.py"))["show"]
show(here, Path(sys.argv[1]), title, heading, summary, examples, rejected)
