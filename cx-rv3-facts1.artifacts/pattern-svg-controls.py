from svg_edits import change,run

for stem,mark,old,new in [
    ('book/c6_05_match_on_ref', 's@L4:dot:acquire+static_lend+static_borrow+static_die+static_reacquire+ref_go_out_of_scope',old,new)
    for old,new in [
      ("In the Some arm","In the None arm"),("String","str"),
      ("opt’s Some","opt’s Other"),("holds an immutable reference","holds a mutable reference"),
      ("println! borrows","print! borrows"),("borrows s immutably","borrows s mutably"),
      ("borrows s immutably","borrows opt immutably"),
      ("direct use of s","direct use of opt"),
      ("Both borrows end","Both borrows start"),
      ("when println! returns","when println! starts"),
    ]
]:
    change(stem,mark,"pattern reference",old,new)
for stem,mark,old,new in [
    ("else_if_let_name_reuse","x@b3_p1@L9:dot:static_borrow+acquire","the String in a","the String in b"),
    ("else_if_let_name_reuse","x@b3_p0@L11:dot:static_borrow+acquire","the String in b","the String in a"),
    ("else_if_let_name_reuse","x@b3_p0@L11:dot:static_borrow+acquire","None then Some","Some then None"),
    ("match_arm_macro_ref_binding","s@L9:dot:acquire+static_lend+static_borrow+static_die+static_reacquire+ref_go_out_of_scope","Both borrows end when println!", "Both borrows end when eprintln!"),
    ("iflet_one_line_ref_binding","s@L6:dot:static_borrow+acquire+static_lend+static_die+static_reacquire+ref_go_out_of_scope","s holds","opt holds"),
]:
    change(stem,mark,"pattern reference",old,new)
change("book/c15_03_ref_deref","x@L4:dot:static_lend+static_reacquire+conditional_release","assertion reporter",
    "The immutable borrow of x ends", "If this assert_eq! fails, the immutable borrow of x ends")
run()
