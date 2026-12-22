fn clean(input: &mut String) -> &str {
    if input.ends_with('\n') {
        input.pop();
    }
    let trimmed = input.trim();
    trimmed
}

fn main() {
    let mut line = String::from("  yes \n");
    let answer = clean(&mut line);
    match answer {
        "yes" => println!("ok"),
        other => println!("what is {other}?"),
    }
    line.push('?');
    println!("{line}");
}
