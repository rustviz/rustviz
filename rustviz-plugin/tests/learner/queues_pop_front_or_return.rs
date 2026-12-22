use std::collections::VecDeque;

fn next_name(line: &mut VecDeque<String>) -> String {
    let Some(name) = line.pop_front() else {
        return String::from("nobody");
    };
    if line.is_empty() {
        println!("last one");
    }
    name
}

fn main() {
    let mut line = VecDeque::from([String::from("Ann")]);
    println!("{}", next_name(&mut line));
    println!("{}", next_name(&mut line));
}
