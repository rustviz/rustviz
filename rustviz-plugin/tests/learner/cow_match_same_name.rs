// Fixed error[E0515]: cannot return reference to local variable `spaced`
use std::borrow::Cow;

fn tidy(line: &str) -> Cow<'_, str> {
    if !line.contains('\t') {
        return Cow::Borrowed(line);
    }
    let spaced = line.replace('\t', " ");
    Cow::Owned(spaced)
}

fn main() {
    let lines = [String::from("a\tb"), String::from("plain")];
    for line in &lines {
        let clean = tidy(line);
        match &clean {
            Cow::Borrowed(text) => println!("same: {text}"),
            Cow::Owned(text) => println!("changed: {text}"),
        }
        println!("{} of {}", clean.len(), line.len());
    }
}
