fn add_dot(s: String) -> String {
    s + "."
}
fn main() {
    let line = String::from("Hello");
    let line = add_dot(line);
    let line = if line.len() > 3 { add_dot(line) } else { line };
    let view = &line;
    println!("{view}");
    let line = line.len();
    println!("{line}");
}
