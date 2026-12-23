#![allow(irrefutable_let_patterns, unused_variables, unused_assignments)]

fn deferred(a: String) {
    let value: String;
    if let binding = a {
        value = binding;
    } else {
        println!("dead");
        drop(a);
        println!("still dead");
    }
    println!("join");
}
