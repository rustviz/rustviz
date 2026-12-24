// shape: patterns: match guards on a reference binding inside a for loop.
// Found by ver13 (probes/shapes/s10_guard_borrow_binding.rs).
fn main() {
    let v = vec![
        String::from("a"),
        String::from("bb"),
    ];
    for s in &v {
        match s {
            t if t
                .len()
                > 1 =>
            {
                println!(
                    "long {t}"
                )
            }
            t => println!(
                "short {t}"
            ),
        }
    }
    println!("{}", v.len());
}
