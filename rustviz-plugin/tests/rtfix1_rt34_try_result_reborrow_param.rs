fn pick_prefix<'a>(
    buf: &'a mut String,
    fallback: &'a str,
    check: Result<usize, &'static str>,
) -> Result<&'a str, &'static str> {
    buf.push_str("!");
    let n = {
        let count = check?;
        if count == 0 {
            return Ok(fallback);
        }
        count
    };
    if n < buf.len() {
        Ok(&buf[..n])
    } else {
        Ok(buf.as_str())
    }
}

fn main() {
    let mut s = String::from("hello");
    let fb = String::from("fb");
    let r = pick_prefix(&mut s, &fb, Ok(3));
    println!("{:?}", r);
}
