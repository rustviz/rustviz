fn access(name: &str, age: u32) -> String {
    let answer;
    if !name.is_empty() && age >= 18 {
        answer = format!("welcome {name}");
    } else {
        answer = String::from("sorry");
    }
    println!("{answer}");
    answer
}
