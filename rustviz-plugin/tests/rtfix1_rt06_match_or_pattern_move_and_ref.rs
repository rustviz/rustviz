fn main() {
    let pair = (Some(String::from("left")), None::<String>);
    let chosen = match pair {
        (Some(s), None) | (None, Some(s)) => s,
        _ => String::from("fallback"),
    };
    println!("{}", chosen);

    let mut code = Ok::<String, String>(String::from("ok"));
    match code {
        Ok(ref mut s) | Err(ref mut s) if s.len() < 10 => {
            s.push_str("!");
        }
        _ => {}
    }
    println!("{:?}", code);
}
