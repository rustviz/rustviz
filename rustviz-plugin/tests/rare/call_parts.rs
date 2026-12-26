// The name on the sign, the whole return type and the value
// received by a binding can all differ.
#![allow(dead_code)]

fn words() -> Option<String> { None }
fn count() -> Option<i32> { None }
fn pair() -> (String, String) { (String::new(), String::new()) }
fn nested() -> Option<(String, i32)> { None }
fn find(slot: &mut String) -> Option<&mut String> { Some(slot) }
fn consume<T>(_: T) {}

fn whole() {
    let text = String::new();
    consume(text);
}

fn variant() {
    match words() {
        Some(text) => consume(text),
        None => {}
    }
}

fn repeat(stack: &mut Vec<String>) {
    while let Some(next) = stack.pop() {
        consume(next);
    }
}

fn number() {
    let Some(n) = count() else { return };
    consume(n);
}

fn two() {
    let (left, right) = pair();
    consume(right);
    consume(left);
}

fn nested_fields() {
    if let Some((word, index)) = nested() {
        consume((index, word));
    }
}

fn link(slot: &mut String) {
    if let Some(r) = find(slot) {
        r.clear();
    }
}

fn choice(mut a: Option<String>, b: String) {
    match (&mut a, b) {
        (Some(x), y) => x.push_str(&y),
        other => consume(other),
    }
}

fn late(first: String, second: Option<i32>) -> Option<usize> {
    let pair = (first, second?);
    Some(pair.0.len())
}

fn main() {}

struct Words { left: String, right: String }
fn make() -> Words { Words { left: String::new(), right: String::new() } }

fn overwrite(mut left: String, mut right: String) {
    consume((&left, &right));
    Words { left, right } = make();
    consume((left, right));
}

fn direct() -> String { make().right }
fn wrapped() -> (String, usize) { (make().left, 0) }

fn complete() {
    match words() {
        Some(x) if x.is_empty() => consume(x),
        other => consume(other),
    }
}

fn extract() -> Option<String> {
    let word = words()?;
    Some(word)
}

fn built() -> Option<()> {
    let pair = (0, words()?);
    consume(pair);
    Some(())
}

fn fallible() -> Result<i32, ()> { Ok(1) }
fn copied() -> Result<(), ()> {
    let pair = (true, fallible()?);
    consume(pair);
    Ok(())
}
