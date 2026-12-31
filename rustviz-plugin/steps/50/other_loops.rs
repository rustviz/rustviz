fn make() -> String { String::new() }
fn take(x: String) {}

fn grouped(c: bool, mut s: String) { (while c {}); }
fn grouped_condition(c: bool, mut s: String) { while (c) {} }
fn grouped_action(c: bool, mut s: String) { while c { s = (make()); } }
fn grouped_argument(c: bool, mut s: String) { while c { take((s)); s = make(); } }
fn labelled(c: bool, mut s: String) { 'again: while c {} }
fn mutable_condition(mut c: bool, mut s: String) { while c {} }
fn fixed(c: bool, s: String) { while c {} }
fn two_conditions(c: bool, b: bool, mut s: String) { while c {} }
fn extra_action(c: bool, mut s: String) { while c { s = make(); s = make(); take(s); } }
fn missing_semicolon(c: bool, mut s: String) { while c { s = make() } }
fn initial_action(c: bool, mut s: String) { s = make(); while c {} }
fn after_loop(c: bool, mut s: String) { while c {} take(s); }
fn condition_value(c: bool, mut s: String) { while false {} }
fn another_operand(c: bool, mut s: String) { while c { take(make()); } }
fn explicit_break(c: bool, mut s: String) { while c { break; } }
fn plain_loop(c: bool, mut s: String) { loop {} }
fn erased_action(c: bool, mut s: String) { while c { #[cfg(any())] take(s); } }
fn constructor(c: bool, mut s: String) { while c { s = String::new(); } }
fn returned(c: bool, mut s: String) { return while c {}; }
fn hidden_loop(c: bool, mut s: String) { while c {} } // rustviz: skip
