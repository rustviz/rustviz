// Cleanup identities are MIR places, even when presentation labels change.
// rustc prints: taken, left, payload, tail (one destructor per Item).
struct Item(&'static str);
impl Drop for Item {
    fn drop(&mut self) {
        println!("{}", self.0);
    }
}
struct Pair {
    taken: Item,
    left: Item,
}
fn cleanup() {
    let pair = Pair { taken: Item("taken"), left: Item("left") };
    drop(pair.taken);
}
fn nested_empty() {
    let pair = (Some(Item("payload")), Item("tail"));
    let Some(payload) = pair.0 else { return };
    drop(payload);
}
fn main() {
    cleanup();
    nested_empty();
}
