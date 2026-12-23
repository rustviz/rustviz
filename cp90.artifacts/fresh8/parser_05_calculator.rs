enum Command {
    Add(f64),
    Multiply(f64),
    Reset,
}

fn parse(line: &str) -> Result<Command, std::num::ParseFloatError> {
    if line == "reset" {
        return Ok(Command::Reset);
    }
    let (operator, rest) = line.split_at(1);
    let number: f64 = rest.trim().parse()?;
    if operator == "*" {
        Ok(Command::Multiply(number))
    } else {
        Ok(Command::Add(number))
    }
}

fn main() {
    let mut total = 0.0;
    for line in ["+ 4", "* 2.5", "+ two"] {
        match parse(line) {
            Ok(Command::Add(number)) => total += number,
            Ok(Command::Multiply(number)) => total *= number,
            Ok(Command::Reset) => total = 0.0,
            Err(error) => println!("skipping '{}': {}", line, error),
        }
    }
    println!("total: {}", total);
}
