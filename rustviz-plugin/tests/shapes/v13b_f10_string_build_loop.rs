// shape: strings: format! / push_str / push building strings in two loops.
// Found by ver13b (probes/fresh/f10_string_build_loop.rs).
fn main() {
    let names = vec!["ann", "bo", "cy"];
    let mut out = String::new();
    for (i, n) in names.iter().enumerate() {
        let piece = format!("{}:{}", i, n);
        out.push_str(&piece);
        if i + 1 < names.len() {
            out.push_str(", ");
        }
    }
    let mut lines = Vec::new();
    for n in &names {
        let mut line = String::from(*n);
        line.push('!');
        lines.push(line);
    }
    println!("{out} {:?}", lines);
}
