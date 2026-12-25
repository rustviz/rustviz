// Two declarations share one token in the input of the macro.
// "s gets a String." Then "s₂ gets a usize." s₂ is a new binding,
// so the unused String still needs to be dropped.
macro_rules! twice {
    ($name:ident) => {
        let $name = String::new();
        let $name = 1usize;
    };
}
fn main() {
    twice!(s);
}
