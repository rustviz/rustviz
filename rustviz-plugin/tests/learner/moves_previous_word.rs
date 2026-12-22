fn main() {
    let words = vec![String::from("the"), String::from("the"), String::from("cat")];
    let mut previous: Option<String> = None;
    for word in words {
        if let Some(last) = previous {
            if last == word {
                println!("repeated {last}");
            }
        }
        previous = Some(word);
    }
    println!("ended with {previous:?}");
}
