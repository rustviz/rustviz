use std::str::FromStr;

fn parse_list<T: FromStr>(text: &str) -> Result<Vec<T>, String> {
    let mut values = Vec::new();
    for part in text.split(',') {
        match part.trim().parse::<T>() {
            Ok(value) => values.push(value),
            Err(_) => return Err(format!("cannot read '{}'", part)),
        }
    }
    Ok(values)
}

fn main() -> Result<(), String> {
    let line = String::from("3, 14, 15");
    let numbers: Vec<i32> = parse_list(&line)?;
    println!("{:?}", numbers);

    let flags = parse_list::<bool>("true, maybe");
    if let Err(message) = &flags {
        println!("{}", message);
    }

    let decimals: Vec<f64> = parse_list("1.5, 2.5")?;
    println!("{} decimals", decimals.len());
    Ok(())
}
