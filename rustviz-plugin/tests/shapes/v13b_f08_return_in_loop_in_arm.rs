// shape: loops: return inside loop inside a match arm with an owned payload.
// Found by ver13b (probes/fresh/f08_return_in_loop_in_arm.rs); class CR18.
enum Cmd {
    Find(String),
    Count,
}
fn run(cmd: Cmd, items: &Vec<String>) -> Option<usize> {
    match cmd {
        Cmd::Find(target) => {
            let mut i = 0;
            loop {
                if i >= items.len() {
                    break;
                }
                if items[i] == target {
                    return Some(i);
                }
                i += 1;
            }
            None
        }
        Cmd::Count => Some(items.len()),
    }
}
fn main() {
    let items = vec![String::from("a"), String::from("b")];
    println!("{:?}", run(Cmd::Find(String::from("b")), &items));
    println!("{:?}", run(Cmd::Count, &items));
}
