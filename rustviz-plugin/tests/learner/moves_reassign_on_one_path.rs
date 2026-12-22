fn store(s: String) {
    println!("stored {s}");
}
fn main() {
    let mut draft = String::from("one");
    let full = draft.len() > 2;
    if full {
        store(draft);
        draft = String::from("two");
        println!("fresh page");
    }
    draft.push('!');
    println!("{draft}");
    store(draft);
}
