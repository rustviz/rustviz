const LIMIT: usize = 3;
static GREETING: &str = "hello";

fn repeat(times: usize) -> String {
    let mut out = String::new();
    for round in 0..times {
        if round == LIMIT {
            break;
        }
        out.push_str(GREETING);
    }
    out
}

fn main() {
    let text = repeat(5);
    let short = &GREETING[..2];
    println!("{short} {text}");
    println!("{}", LIMIT);
}
