// shape: closures: a ? on an Option inside a closure.
// Found by ver13 (probes/shapes/s42_question_closure_option.rs); class NC2.
fn main() {
    let names = vec![String::from("ann"), String::from("bob")];
    let first_upper = |v: &Vec<String>| -> Option<char> {
        let first = v.first()?;
        let c = first.chars().next()?;
        Some(c.to_ascii_uppercase())
    };
    let c = first_upper(&names);
    println!("{:?} {}", c, names.len());
}
