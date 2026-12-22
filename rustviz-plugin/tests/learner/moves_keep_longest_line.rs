// Fixed error[E0597]: `line` does not live long enough
fn main() {
    let mut longest = String::new();
    for n in [7, 1200, 35] {
        let line = format!("item {n}");
        if line.len() <= longest.len() {
            println!("shorter: {line}");
            continue;
        }
        longest = line;
    }
    println!("longest: {longest}");
}
