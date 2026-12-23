fn main() {
    let answers = vec!["ownership", "borrow", "trait"];
    let given = vec!["ownership", "copy", "trait"];
    let mut score = 0;
    let mut wrong = Vec::new();

    for i in 0..answers.len() {
        if answers[i] == given[i] {
            score += 1;
        } else {
            wrong.push(answers[i]);
        }
    }

    println!("Score: {}", score);
    if wrong.is_empty() {
        println!("Perfect!");
    } else {
        println!("Study these again:");
        for word in &wrong {
            println!("- {}", word);
        }
    }
}
