#![allow(unused)]

// Each example starts with at least one ASCII character.
fn suffix(text: &mut String) {
    let rest = &text[1..];
    println!("{rest}");
    text.push('!');
}

fn heading(text: &mut String) -> &str {
    &text[..1]
}

fn choose(text: &mut String, first: bool) {
    let piece = if first { &text[..1] } else { &text[1..] };
    println!("{piece}");
    text.push('.');
}
