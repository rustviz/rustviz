// Each alternative can evaluate this guard, which declares one binding.
// "held is an immutable reference to s." A second evaluation doesn't
// shadow the name. Both borrows end before s.clear().
fn test(flag: (bool, bool), mut s: String) {
    match flag {
        (true, _) | (_, true) if {
            let held = &s;
            held.is_empty()
        } => (),
        _ => (),
    }
    s.clear();
}
fn main() {}
