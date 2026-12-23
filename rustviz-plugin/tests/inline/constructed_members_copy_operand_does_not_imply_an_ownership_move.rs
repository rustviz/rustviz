enum Item { Label(&'static str) }
impl Drop for Item { fn drop(&mut self) {} }
fn f(mut item: Option<Item>, mut values: Box<[Item; 2]>, take: bool) {
    if take { let [first, _] = *values; drop(first); }
    item = Some(Item::Label("next"));
    *values = [Item::Label("left"), Item::Label("right")];
    drop(item);
    drop(values);
}
