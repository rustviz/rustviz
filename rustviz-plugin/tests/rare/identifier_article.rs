// Ordinary words can be identifiers. Capitalization must preserve them.
// "the isn't mut, so you can't reassign it or borrow it mutably."
// "what gets a String." The name of a variable is case sensitive.
fn main() {
    let the = String::from("a");
    let what = the;
    drop(what);
}
