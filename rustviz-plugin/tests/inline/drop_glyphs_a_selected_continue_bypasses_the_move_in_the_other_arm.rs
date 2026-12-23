// a shared cleanup used by three distinct continues
fn collect_long(items: Vec<Option<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let s = match item {
            Some(s) if s.len() < 3 => continue,
            Some(ref s) if s.len() > 4 => s.clone(),
            Some(_) => continue,
            None => continue,
        };
        out.push(s);
    }
    out
}
fn main() {let _=collect_long(vec![Some(String::from("abcd"))]);}
