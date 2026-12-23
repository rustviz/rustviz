fn describe_age(input: &str) -> String {
    let Ok(age) = input.trim().parse::<u32>() else {
        return format!("'{}' is not a number", input);
    };

    if age < 18 {
        String::from("a minor")
    } else {
        String::from("an adult")
    }
}

fn main() {
    let answers = vec![String::from("42"), String::from("twelve"), String::from("7")];
    for answer in &answers {
        let description = describe_age(answer);
        println!("{} => {}", answer, description);
    }
}
