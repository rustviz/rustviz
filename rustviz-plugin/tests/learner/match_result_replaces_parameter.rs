// Fixed error[E0384]: cannot assign to immutable argument `text`
fn shorten(mut text: String, limit: usize) -> String {
    if limit == 0 {
        return text;
    }
    while text.chars().count() > limit {
        text = match text.rsplit_once(' ') {
            Some((start, _)) => start.to_string(),
            None => String::from("..."),
        };
    }
    text
}

fn main() {
    let title = String::from("The Old Man and the Sea");
    println!("{}", shorten(title, 11));
}
