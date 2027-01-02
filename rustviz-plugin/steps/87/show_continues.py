"""Build one offline page from the checked examples of continue."""
from pathlib import Path
from runpy import run_path
import sys

here = Path(__file__).resolve().parent
examples = [
    ("continuing", "Back to the test or the body",
     "Start with the first two loops. Where does each arrow on the left go? In two_ways_to_continue, which jump drops the copy?"),
    ("read_on_return", "Who needs the next read?",
     "In different_writers, point at the two left arrows for first, then for second. Which String does r borrow on each way back?"),
    ("other_ways", "The same destination",
     "In both_ways the two continues lead to the same place. Select one arm. What happens to the other arrow? Compare either_arm."),
    ("returning_a_book", "Moving and replacing a book",
     "In supply_one_book, can copy be assigned twice? Compare before_giving_it_back. When does book hold a String when it goes out of scope?"),
    ("choose_a_jump", "Which arm goes back?",
     "In a_book_on_each_shelf, look for a drop of book in each arm. Then follow all four ways back in three_departures."),
    ("next_page", "A new borrow or the old one?",
     "In move_the_reference, what does r point to when the loop starts again? Compare the borrow in edit_the_list. Where can pages be changed?"),
    ("at_the_header", "A read after a jump",
     "Compare read_another_time and read_again_on_the_right. Try to change page just above each continue. Where is p needed again?"),
]
rejected = [
    ("cannot_continue", 3, [
        ("E0382", "The next iteration would move book again. The continue skips the assignment that gives book a new String."),
        ("E0384", "The next iteration would assign to book again. The binding is immutable."),
        ("E0506", "The next iteration can read through r, so book stays borrowed at the assignment."),
        ("E0382 and E0596", "The call to take moved copy. The binding is also immutable. Either one prevents a mutable borrow here."),
    ]),
]
show = run_path(str(here.parent / "loop_page.py"))["show"]
show(here, Path(sys.argv[1]), "Where does a continue lead?", "Why the compiler says no",
     "A left arrow goes back for another iteration. It starts at a continue or at the end of the body. "
     "A right arrow leaves the loop at a break or at the test of a while.",
     examples, rejected)
