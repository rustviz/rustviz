#![allow(unused)]

// Both positions are character boundaries, in order.
fn send<'a>(text: &'a mut String, start: usize, end: usize) -> &'a str {
    &text[start..end]
}

fn size(text: &mut String, start: usize, end: usize) -> usize {
    let bytes = text[start..end].len();
    text.push('.');
    bytes
}
