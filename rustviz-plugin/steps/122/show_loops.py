"""Build one offline reading page from the eleven checked .page.json files."""
from pathlib import Path
from runpy import run_path
import sys

here = Path(__file__).resolve().parent
examples = [
    ("while_examples", "The second time round",
     "Compare the first two loops. At the test, can you move s? Follow the arrow back from the bottom. What does s own when the body starts again?"),
    ("where_the_use_is", "After the loop or on the next turn?",
     "Point at s just below the assignment on L6. Where is it needed next? Compare the same place in replace_before_any_use."),
    ("borrow_in_while", "When can I change the book?",
     "Compare read_in_the_next_iteration and borrow_ends_in_loop. Which address is needed above the next test?"),
    ("plain_loop", "A loop without a test",
     "Find replace_the_book and move_after_assigning. When can you move the book? What needs to be true on the way back?"),
    ("leaving", "A break leaves the loop",
     "In set_once, can book be assigned twice? In close_a_book, find both ways that copy can leave its block."),
    ("continuing", "A continue goes back",
     "Compare the first two continue arrows. Where do they lead? In two_ways_to_continue, which jump drops the copy?"),
    ("at_the_header", "Who needs the next read?",
     "Compare read_another_time and read_again_on_the_right. Look just above each continue. Can you change page there?"),
    ("local_book", "A different book on each visit",
     "At L6, can you use page? Follow its column to the continue on L11. Which book goes out of scope? In two_ends, find both places where this can happen."),
    ("results_in_a_loop", "A reference returned by a call",
     "In waiting_for_the_choice, what must stay borrowed while the second argument to compare is chosen? Which address can come back to the top?"),
    ("when_the_book_changed", "When was the book replaced?",
     "Compare page in each loop. Does the assignment that prevents a new read belong before the loop, on the way out, or on an earlier turn?"),
    ("new_assignments", "Only the last assignment supplies the value",
     "In choose_a_book, which String reaches the test? In check_the_next_ticket, find the two assignments that can supply the next ticket."),
]
rejected = [
    ("../87/cannot_repeat", 2, [
        ("E0382", "Another iteration would move the same book again."),
        ("E0506", "The next iteration can still read r. That keeps the book borrowed at the assignment."),
    ]),
    ("../87/missing_book", 2, [
        ("E0381", "The test can skip the whole body. The assignment before the break would never happen on that path."),
        ("E0382", "There is a path back to take without a new book."),
    ]),
    ("../87/cannot_continue", 3, [
        ("E0382", "The continue skips the assignment. The next iteration would move book again."),
        ("E0384", "Another iteration would assign to book again. The binding is immutable."),
        ("E0506", "The continue leads back to a read of r. The assignment conflicts with the borrow that read needs."),
        ("E0382 and E0596", "The call to take moved copy. The binding is also immutable. Either one prevents a mutable borrow here."),
    ]),
]
show = run_path(str(here.parent / "loop_page.py"))["show"]
show(here, Path(sys.argv[1]), "What’s still true the second time round?",
     "Why the compiler says no",
     "A left arrow goes back for another iteration. A right arrow leaves the loop. "
     "Select a branch to see which visits it shares with a mark.",
     examples, rejected)
