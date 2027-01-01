fn save(text: String) -> bool {
    println!("Saving {text}");
    !text.is_empty()
}

fn main() {
    let mut draft = String::from("First chapter");
    let online = true;
    let done = online && save(draft);
    let leaving = false;

    if done || leaving {
        draft = String::new();
    } else if online && !done {
        draft = String::from("Try again");
    } else {
        draft = String::from("Start a local copy");
    }
    println!("Editor: {draft}");
}
