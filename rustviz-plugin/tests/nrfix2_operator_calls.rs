// nrfix2 (D19/D52): an operator or a desugared call is named as written,
// never as a call to its symbol or its trait method (`+`, `add_assign`,
// `index`).
fn branch_value(o: Option<String>) -> String {
    match o {
        Some(s) if s.len() > 3 => s,
        Some(s) => s + "!",
        None => String::new(),
    }
}

fn through_ref(r: &mut String) {
    *r += "c";
}

fn nested_index(slots: Vec<&usize>) -> usize {
    let value = *slots[
        *slots[0]
    ];
    value
}

fn main() {
    let o = Some(String::from("a"));
    let r = match o {
        Some(s) if s.len() > 3 => s,
        Some(s) => s + "!",
        None => String::new(),
    };
    let mut t = branch_value(Some(r));
    through_ref(&mut t);
    let one = 1;
    let joined = String::from("x") + &t;
    println!("{} {} {}", t, joined, nested_index(vec![&one, &one]));
}
