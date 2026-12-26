enum Item { Text { body: String }, Count(usize), Nothing }
struct Row { a: Item, b: Item }
fn pick(row: Row) {
    let r = match row {
        Row { a: Item::Text { ref body }, .. }
        | Row { b: Item::Text { ref body }, .. } => body,
        _ => return,
    };
    let _ = r.len();
}
fn options(pair: (Option<String>, Option<String>)) {
    if let (Some(ref x), _) | (_, Some(ref x)) = pair {
        println!("{}", x);
    }
}
fn different(left: Option<String>, right: Option<String>) {
    let Some(x) = left else { return };
    let Some(y) = right else { return };
    drop((x,y));
}
fn nested(pair: (Option<Option<String>>, Option<Option<String>>)) {
    if let (Some(Some(x)), _) | (_, Some(Some(x))) = pair {
        drop(x);
    }
}
fn single(value: Option<String>) {
    if let Some(x) = value {
        drop(x);
    }
}
fn main() {}
fn fixed(arr: [Option<String>; 2]) {
    if let [Some(s), None] | [None, Some(s)] = arr {
        drop(s);
    }
}
fn ends(xs: &[String]) {
    if let [first, .., before, last] = xs {
        drop((first, before, last));
    }
}
fn dynamic(arr: [String; 2], k: usize) {
    let x = &arr[k];
    let _ = x.len();
}
enum Word { Text { body: String } }
enum Envelope { Pair { a: Word, b: Word } }
fn only_a(mut p: Envelope) {
    let Envelope::Pair { a: Word::Text { body: ref mut x }, .. } = p;
    let n = 0;
    drop(x);
}
fn only_b(mut p: Envelope) {
    let Envelope::Pair { b: Word::Text { body: ref mut x }, .. } = p;
    let n = 0;
    drop(x);
}
enum Duo { Pair(String, String) }
fn whole(mut p: Duo) {
    let Duo::Pair(ref mut one, two) = p;
    one.push_str("!");
    drop(two);
}
fn first_only(p: Duo) {
    let Duo::Pair(one, _) = p;
    drop(one);
}
