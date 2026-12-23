fn is_yes(answer: &str) -> Option<bool> {
    let answer = answer.trim().to_lowercase();
    match answer.as_str() {
        "y" | "yes" => Some(true),
        "n" | "no" => Some(false),
        _ => None,
    }
}

fn main() {
    let answers = ["maybe", "YES", "no"];
    let mut index = 0;
    let decision = loop {
        if index >= answers.len() {
            break None;
        }
        if let Some(value) = is_yes(answers[index]) {
            break Some(value);
        }
        println!("Please answer yes or no");
        index += 1;
    };
    match decision {
        Some(true) => println!("Let's go!"),
        Some(false) => println!("Maybe next time"),
        None => println!("No answer"),
    }
}
