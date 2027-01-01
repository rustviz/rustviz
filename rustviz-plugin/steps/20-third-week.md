# Twenty programs after lists

[These programs](20/third_week.rs) are the sample, chosen before
adding any of the lessons below. Run each body as an independent
main with the pinned nightly, edition 2024. All twenty compiled.
Require both a complete checked path and a page with a drawing.
An outside notice is a missed program. A disagreement would be a
different problem. This is a sample of common questions, not an
estimate of the share of student programs that work.

| First obstacle after lists | Programs |
|---|---|
| Reading through brackets | first_number, total_score, borrow_a_title, last_seat, price_label |
| Comparing Strings | same_title, different_names, alphabetical_order |
| Converting a borrow for a call or operator | add_surname, join_names, reverse_pages, sort_numbers |
| A calculation or a String result inside printing | next_page, count_tickets, copy_a_message |
| A receiver without a name | count_colors, copy_length |
| Already drawn | last_ticket, count_books, give_a_point |

The first four bracket programs use Vec with usize. The fifth
selects part of a String. This split matters to the argument.
There is no insertion or assignment at an index in this sample.
The conversion group has two String and two slice receivers.

## After comparing and formatting

[Comparisons](20-comparisons.md) add three drawings.
[Printing calculations](20-printed-values.md) adds two and
printing a cloned String adds one. This brings the same sample
from three to **nine**. The sample does not give extra credit
for printing a list directly or for the two ways of printing
a temporary Option in [print_books](20/print_books.rs).

The four Vec bracket examples need the indexing branch.
That branch already reads a borrowed element and a number
assigned from an index. A calculation that uses an index
needs the same returned reference to reach the load. The
String range is a separate case on the indexing branch.

## After unnamed receivers

[Giving the receiver a column](20-receivers.md) adds
count_colors and copy_length. Eleven of the original
twenty now draw. The four remaining programs that do
not use brackets all need a conversion. In two of them
the receiver becomes a slice of elements. In the other
two a borrowed String supplies a str.

## After borrowing the contents

[Conversions at a call](20-call-conversions.md) add add_surname,
join_names, reverse_pages and sort_numbers. Fifteen of twenty
draw. The five that use brackets remain outside this branch.
In [borrowing_contents](20/borrowing_contents.rs) compare sort
with pop. Both borrow the same vector. Only pop starts with a
reservation on the vector itself.

## After joining with 65-brackets

The first_number and borrow_a_title programs both use an
address returned by indexing. In price_label a range starts
at byte one and runs to the end of a String. Those three now
draw, bringing the same sample to eighteen. The two outstanding
copies, in total_score and last_seat, supply arithmetic directly.
