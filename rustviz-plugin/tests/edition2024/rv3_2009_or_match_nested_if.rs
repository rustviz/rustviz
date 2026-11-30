fn main() {
    let s = String::from("rust");
    let mut b = Box::new(s);
    let m = &mut *b;
    let r = &*m;
    match r.as_str() {
        "hi" | "ab" => {
            let mut r2 = r;
        }
        _ => {
            let s2 = if b.len() > 2 { String::from("hey") } else { format!("{}!", b) };
        }
    }
}
