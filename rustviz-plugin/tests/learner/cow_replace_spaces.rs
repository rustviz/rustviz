use std::borrow::Cow;

fn clean(input: &str) -> Cow<'_, str> {
    if input.contains(' ') {
        let fixed = input.replace(' ', "_");
        Cow::Owned(fixed)
    } else {
        Cow::Borrowed(input)
    }
}

fn main() {
    let title = String::from("my file");
    let safe = clean(&title);
    println!("{} -> {}", title, safe);
    let owned = safe.into_owned();
    drop(title);
    println!("{}", owned);
}
