#[derive(Debug)]
enum Problem {
    Missing,
    Bad(String),
}

fn check(n: u32) -> Result<u32, Problem> {
    if n == 0 {
        Err(Problem::Missing)
    } else {
        Err(Problem::Bad(String::from("bad")))
    }
}

fn catch_missing(n: u32) {
    match check(n) {
        Ok(v) => println!("{v}"),
        Err(Problem::Bad(text)) => println!("{text}"),
        Err(error) => println!("{error:?}"),
    }
}

fn catch_bad(n: u32) {
    match check(n) {
        Ok(v) => println!("{v}"),
        Err(Problem::Missing) => println!("none"),
        Err(error) => println!("{error:?}"),
    }
}

fn catch_any(n: u32) {
    match check(n) {
        Ok(v) => println!("{v}"),
        Err(error) => println!("{error:?}"),
    }
}
