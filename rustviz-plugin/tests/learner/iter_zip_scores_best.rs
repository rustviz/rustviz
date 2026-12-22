fn main() {
    let names = vec![String::from("Ana"), String::from("Bo")];
    let mut scores = [70, 85];
    let mut best: Option<(&String, i32)> = None;
    for (name, score) in names.iter().zip(scores.iter_mut()) {
        *score += 5;
        match best {
            Some((_, top)) if top >= *score => {}
            _ => best = Some((name, *score)),
        }
    }
    println!("{scores:?}");
    if let Some((name, top)) = best {
        println!("{name}: {top}");
    }
}
