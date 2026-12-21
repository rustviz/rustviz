// shape: closures: a closure defined above its call.
// Found by str8 (CR50).
fn shared_above_call() {
    let mut s = String::from("hi");
    let len = || s.len();
    println!("{}", s);
    let n = len();
    s.push('!');
    println!("{} {}", s, n);
}

fn mut_above_call() {
    let mut s = String::from("hi");
    let mut append = || {
        s.push('!');
    };
    let tag = String::from("ok");
    append();
    println!("{} {}", s, tag);
}

fn main() {
    shared_above_call();
    mut_above_call();
}
