fn is_palindrome(text: &str) -> bool {
    let mut letters = Vec::new();
    for c in text.chars() {
        if c.is_alphabetic() {
            letters.push(c.to_ascii_lowercase());
        }
    }

    let mut left = 0;
    let mut right = letters.len();
    while left < right {
        right -= 1;
        if letters[left] != letters[right] {
            return false;
        }
        left += 1;
    }
    true
}

fn main() {
    let phrase = String::from("Never odd or even");
    if is_palindrome(&phrase) {
        println!("'{}' is a palindrome", phrase);
    } else {
        println!("'{}' is not a palindrome", phrase);
    }
}
