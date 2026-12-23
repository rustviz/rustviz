fn total(lines: &[String]) -> Result<u32, String> {
    let mut sum = 0;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let Ok(number) = line.parse::<u32>() else {
            return Err(format!("cannot read {}", line));
        };
        sum += number;
    }
    Ok(sum)
}

fn main() {
    let mut lines = vec![String::from("10"), String::new(), String::from("5")];
    println!("{:?}", total(&lines));

    lines.push(String::from("five"));
    let result = total(&lines);
    if let Err(message) = result {
        println!("Problem: {}", message);
    }
}
