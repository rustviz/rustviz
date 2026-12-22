#[derive(Debug)]
enum Problem {
    Missing,
    Bad(String),
}

fn check(n: i32) -> Result<i32, Problem> {
    if n == 0 { Err(Problem::Missing) } else if n < 0 { Err(Problem::Bad(n.to_string())) } else { Ok(n) }
}

fn main() {
    match check(0) {
        Ok(n) => println!("{n}"),
        Err(Problem::Bad(text)) => println!("bad: {text}"),
        Err(error) => println!("{error:?}"),
    }
}
