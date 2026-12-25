struct Two<'a> { a: &'a String, b: &'a String }
fn see(_: &Two<'_>) {}
fn swap(a: String, b: String, c: bool) {
    let pair = if c { Two{a: &a, b: &b} } else { Two{a: &b, b: &a} };
    see(&pair);
    let moved = pair;
    see(&moved);
}
fn keep<'a>(bag: &mut Vec<&'a String>, value: &'a String) {
    bag.push(value);
}
fn call(a: String) {
    let mut bag = Vec::new();
    keep(&mut bag, &a);
    let moved = bag;
    drop(moved);
}
fn maybe(a: String, c: bool) {
    let mut bag = Vec::new();
    if c { keep(&mut bag, &a); }
    let moved = bag;
    drop(moved);
}
fn changing(a: String, b: String, other: String, c: bool) {
    let mut pair = if c { Two{a: &a, b: &b} } else { Two{a: &b, b: &a} };
    pair.a = &other;
    see(&pair);
}
struct Line<'a>{ label: &'a String }
fn read(_: Line<'_>) {}
fn projected(text: String) {
    let earlier = Line{label: &text};
    let copy = Line{label: earlier.label};
    read(copy);
}
struct Through<'a> { text: &'a mut String, tag: &'a String }
fn read_after(t: &Through<'_>) { let _ = t.tag; }
fn written(mut text: String, tag: String) {
    let value = Through{text: &mut text, tag: &tag};
    *value.text = String::new();
    read_after(&value);
}
