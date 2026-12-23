fn main() {
    let mut buffer = String::from("one");
    let mut view = &buffer;
    println!("View: {}", view);

    buffer.push_str(" two");
    view = &buffer;
    println!("View again: {}", view);

    buffer.clear();
    buffer.push_str("three");
    view = &buffer;
    println!("Last view: {} ({} bytes)", view, view.len());
}
