fn runs(text: &str) -> String {
    let mut letters = text.chars();
    let mut result = String::new();
    let Some(mut last) = letters.next() else {
        return result;
    };
    let mut count = 1;
    for letter in letters {
        if letter == last {
            count += 1;
        } else {
            result.push_str(&format!("{last}{count}"));
            last = letter;
            count = 1;
        }
    }
    result.push_str(&format!("{last}{count}"));
    result
}

fn main() {
    println!("{} {:?}", runs("aaabcc"), runs(""));
}
