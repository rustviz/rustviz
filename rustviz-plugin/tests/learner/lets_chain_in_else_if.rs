fn describe(answer: Result<String, String>, strict: bool) -> String {
    if let Ok(text) = &answer
        && text.len() < 4
    {
        format!("short {text}")
    } else if let Err(problem) = answer
        && strict
    {
        problem
    } else {
        String::from("fine")
    }
}

fn main() {
    println!("{}", describe(Ok(String::from("yes")), true));
    println!("{}", describe(Err(String::from("lost")), true));
    println!("{}", describe(Err(String::from("late")), false));
}
