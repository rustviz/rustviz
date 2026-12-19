"""Edit one style and element. Require a reason at the edited mark."""
from svg_edits import change,run
def alter(f,m,*tests):
    for old,new in tests:
        change(f,m,"loan end by origin",old,new)


f="rv3_v2_iterator_contents"
alter(f,"values@L12:dot:static_reacquire+static_lend+branch",
      ("from L11","from L12"),("for values[1]","for values[0]"),
      ("from L11","for values[1]"),("for values[1]","from L11"))
alter(f,"middle>values@L12:arrow:static_die",("from L11","from L12"))
alter("geometry_1907/rv3_1907_1127_35_arrow_along_leg","s@b6_p1@L15:dot:static_lend+static_reacquire",
      ("for a in longest","for b in longest"),("for b in longest","for a in longest"),
      ("for b in longest","for b in length"))
alter("geometry_1907/rv3_1907_2711_35_arrow_along_leg","r>s@L12:arrow:static_die",
      ("for a in longest","for b in longest"),("for b in longest","for a in longest"))
run()
