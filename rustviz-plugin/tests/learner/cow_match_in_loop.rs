use std::borrow::Cow;

fn main() {
    let words = [String::from("hi"), String::from("bye")];
    for word in &words {
        let mut text = Cow::Borrowed(word.as_str());
        if text.len() < 3 {
            text.to_mut().push('!');
        }
        match text {
            Cow::Borrowed(s) => println!("same {}", s),
            Cow::Owned(s) => println!("changed {}", s),
        }
    }
}
