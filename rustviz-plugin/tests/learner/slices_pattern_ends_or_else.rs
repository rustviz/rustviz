// Fixed error[E0499]: cannot borrow `queue` as mutable more than once at a time
fn main() {
    let mut queue = vec![String::from("Ana"), String::from("Bo"), String::from("Cy")];
    if let [first, .., last] = queue.as_mut_slice() {
        first.push_str(" (next)");
        last.push_str(" (last)");
        println!("{first} ... {last}");
    } else {
        println!("too short");
    }
    queue.push(String::from("Di"));
    println!("{queue:?}");
}
