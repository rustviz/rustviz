// Fixed error[E0506]: cannot assign to `line` because it is borrowed
fn main() {
    let mut line = String::from("so very very good");
    let mut short = String::new();
    let mut previous = "";
    for word in line.split(' ') {
        if word == previous {
            continue;
        }
        if !short.is_empty() {
            short.push(' ');
        }
        short.push_str(word);
        previous = word;
    }
    line = short;
    println!("{line}");
}
