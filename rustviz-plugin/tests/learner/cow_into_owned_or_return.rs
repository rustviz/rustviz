use std::borrow::Cow;

fn tidy(text: &str) -> Cow<'_, str> {
    if text.contains('_') {
        return Cow::Owned(text.replace('_', " "));
    }
    Cow::Borrowed(text)
}

fn main() {
    let raw = String::from("big_dog");
    let clean = tidy(&raw);
    let owned = clean.into_owned();
    drop(raw);
    println!("{owned}");
}
