use std::error::Error;

fn average(line: &str) -> Result<f64, Box<dyn Error>> {
    let mut numbers = Vec::new();
    for piece in line.split(',') {
        let number: f64 = piece.trim().parse()?;
        numbers.push(number);
    }
    if numbers.is_empty() {
        return Err("no numbers".into());
    }
    let total: f64 = numbers.iter().sum();
    Ok(total / numbers.len() as f64)
}

fn main() -> Result<(), Box<dyn Error>> {
    let line = String::from("1.5, 2.5");
    let mean = average(&line)?;
    println!("{line}: {mean}");
    Ok(())
}
