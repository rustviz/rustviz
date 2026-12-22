use std::mem;

fn main() {
    let mut a = String::from("tea");
    let mut b = String::from("coffee");
    if a.len() < b.len() {
        mem::swap(&mut a, &mut b);
    }
    let longest = &a;
    println!("{} beats {}", longest, b);
    b.push_str(" with milk");
    println!("{}", b);
}
