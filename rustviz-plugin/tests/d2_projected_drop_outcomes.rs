// D2: MIR drop identity, reinitialization, flags, Box cleanup and unwinding.
// The executable witness prints the old pointees before their replacements,
// and distinguishes normal completion from catch_unwind cleanup.
struct Watch(&'static str);
impl Drop for Watch {
    fn drop(&mut self) { println!("drop {}", self.0); }
}
fn replace(slot: &mut Watch) {
    *slot = Watch("new pointee");
}
fn boxed(slot: &mut Box<Watch>) {
    **slot = Watch("new box payload");
}
fn indexed(values: &mut [Watch; 2], index: usize) {
    values[index] = Watch("new element");
}
fn conditional(take: bool) {
    let mut value = Watch("first");
    if take { drop(value); }
    value = Watch("replacement");
    drop(value);
}
fn payload(take: bool) {
    let value = Some(Watch("optional"));
    if take { if let Some(inner) = value { drop(inner); } }
}
fn allocation() {
    let value = Box::new(Watch("boxed move"));
    let moved = *value;
    drop(moved);
}
fn cleanup(fail: bool) {
    let value = Watch("cleanup");
    if fail { panic!("witness"); }
    std::hint::black_box(&value);
}
fn array_parts(take_first: bool) {
    let values = [Watch("element zero"), Watch("element one")];
    if take_first {
        let [first, _] = values;
        drop(first);
    } else {
        let [_, second] = values;
        drop(second);
    }
}
fn main() {
    let mut value = Watch("old pointee");
    replace(&mut value);
    let mut heap = Box::new(Watch("old box payload"));
    boxed(&mut heap);
    let mut array = [Watch("old element"), Watch("untouched")];
    indexed(&mut array, 0);
    conditional(false);
    conditional(true);
    payload(false);
    payload(true);
    allocation();
    cleanup(false);
    assert!(std::panic::catch_unwind(|| cleanup(true)).is_err());
    array_parts(false);
    array_parts(true);
}
