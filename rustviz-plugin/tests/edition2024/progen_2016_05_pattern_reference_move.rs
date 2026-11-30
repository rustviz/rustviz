fn take_gen<T>(_t: T) {}

fn main() {
    let mut o: Option<String> = None;
    if let Some(x2) = &mut o { take_gen(x2); }
}
