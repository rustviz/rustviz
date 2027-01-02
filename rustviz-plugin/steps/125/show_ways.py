"""show_ways.py FOLDER > PAGE.html: one reading page from the .page.json
files of single functions in leaving_a_test, borrows_and_ends,
on_one_line and library_evening."""
from pathlib import Path
from runpy import run_path
import sys

here = Path(__file__).resolve().parent
examples = [
    ("leave_the_test", "A break inside while let",
     "Find both triangles in the column of find’s result. Which one belongs to the break on L6? Which ways lead to the other?"),
    ("leave_a_match", "A break inside a match",
     "The match holds the result of find. Where is it dropped if finish is true, and where if it’s false?"),
    ("skip_the_other_arm", "An else that goes back",
     "The else has no result to drop. Where did it end on this way?"),
    ("two_open_results", "Two results and two names",
     "Follow the continue on L10. What is dropped there, and in which order?"),
    ("while_nothing_is_found", "A borrow that ends after the loop",
     "Until where is book borrowed? Find the arrow back, and the sentence on L6 that announces it."),
    ("else_on_its_own_row", "On which row does the borrow end?",
     "Compare the sentences on L6 and L8 with the arrow back. Each of them should name its row."),
    ("forever", "A whole loop on one line",
     "One arm makes a value, the other goes back. Can you read the order?"),
    ("library_evening", "A longer program",
     "Which values are still waiting at the break on L21? Why can guide be lent in each iteration?"),
]
rejected = [
    ("cannot_leave", 3, [
        ("E0382", "The break leads to the read below the loop. On this way book has moved."),
        ("E0382", "Only the other arm leaves. This one goes round again and would move book a second time."),
        ("E0502", "page is used below and in the next iteration. So book stays borrowed mutably at the read."),
    ]),
]
show = run_path(str(here.parent / "loop_page.py"))["show"]
show(here, Path(sys.argv[1]), "What does a jump leave behind?",
     "Why the compiler says no",
     "A left arrow goes back for another iteration. A right arrow leaves the loop. "
     "What a jump leaves ends at the jump.",
     examples, rejected)
