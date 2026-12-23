fn make_counter(step: u32) -> impl FnMut() -> u32 {
    let mut total = 0;
    move || {
        total += step;
        total
    }
}

fn apply<F: Fn(&str) -> String>(f: F, words: &[&str]) -> Vec<String> {
    let mut out = Vec::with_capacity(words.len());
    for w in words {
        out.push(f(w));
    }
    out
}

fn main() {
    let mut next = make_counter(5);
    next();
    println!("{}", next());
    let suffix = String::from("!");
    let loud = |w: &str| w.to_uppercase() + &suffix;
    let words = apply(&loud, &["hey", "you"]);
    println!("{:?} {}", words, loud("bye"));
    let mut log = Vec::new();
    let mut note = |text: &str| log.push(text.to_string());
    note("one");
    note("two");
    println!("{}", log.join(","));
}
