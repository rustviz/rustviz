fn check_all(lines: Vec<&str>) -> Result<Vec<u8>, Vec<String>> {
    let mut numbers = Vec::new();
    let mut problems = Vec::new();
    for line in lines {
        match line.parse::<u8>() {
            Ok(number) => numbers.push(number),
            Err(error) => problems.push(format!("{line}: {error}")),
        }
    }
    if problems.is_empty() {
        Ok(numbers)
    } else {
        Err(problems)
    }
}

fn main() {
    let good = check_all(vec!["1", "2"]);
    println!("{good:?}");
    if let Err(problems) = check_all(vec!["1", "two", "300"]) {
        for problem in &problems {
            println!("{problem}");
        }
        println!("{} problems", problems.len());
    }
}
