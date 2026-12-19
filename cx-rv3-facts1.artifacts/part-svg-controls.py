"""Swap the fields, the recipient or the effect on just one physical element and style."""
from svg_edits import change,run
def alter(f,m,*tests):
    for old,new in tests:
        change(f,m,'loop receipt',old,new)

alter("adapter_loops_on_mut_1066","e@b12_p1@L32:dot:acquire",
      ("second field","first field"),("mutable reference moved","immutable reference copied"),
      ("mutable reference moved","mutable reference copied"))
alter("adapter_loops_on_mut_1066","y@b8_p0@L8:dot:acquire",
      ("immutable reference copied","mutable reference moved"),(", y ",", x "))
alter("for_tuple_pattern_move","s@L9:dot:acquire",
      ("second field of","first field of"),("pair’s second","pair’s first"),("String moved","String copied"))
alter("for_tuple_pattern_move","n@L9:dot:acquire",
      ("i32 copied","usize copied"),("first field of","second field of"))
alter("shared_iter_loop_1081","item@L25:dot:acquire",
      ("copied through","copied from"),("i32 copied","i64 copied"))
alter("book/c4_07_first_word_loop","item@L3:dot:acquire",
      ("second field","first field"),("points to","used to point to"))
run()
