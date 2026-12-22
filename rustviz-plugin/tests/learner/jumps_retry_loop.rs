fn attempt(n: u32) -> Result<String, u32> {
    if n > 2 { Ok(format!("ok at {n}")) } else { Err(n) }
}
fn main() {
    let mut n = 0;
    let mut log = String::new();
    let answer = loop {
        match attempt(n) {
            Ok(text) => break text,
            Err(code) if code > 5 => break String::from("gave up"),
            Err(code) => log.push_str(&code.to_string()),
        }
        n += 1;
    };
    println!("{answer} {log}");
}
