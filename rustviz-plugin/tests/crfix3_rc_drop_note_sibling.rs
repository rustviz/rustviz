// CR21: the two s are distinct locals of type Rc<String>. Dropping either
// one decrements the reference count (the String is freed only with the
// last Rc), so each arm's drop gets the Rc note, from that local's MIR type.
use std::rc::Rc;
fn b(cond: bool) {
    if cond { let s = Rc::new(String::from("rc")); let _ = s.len(); }
    else { let s = Rc::new(String::from("rc2")); let _ = s.len(); }
}
fn main() { b(true); }
