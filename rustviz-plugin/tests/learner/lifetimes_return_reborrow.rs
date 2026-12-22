fn grow(text: &mut String) -> &mut String {
    let view = &mut *text;
    view.push('a');
    view.push('b');
    view
}

fn main() {
    let mut text = String::new();
    grow(&mut text).push('c');
    println!("{text}");
}
