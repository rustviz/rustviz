fn width(n: usize) -> usize {
    n + 1
}

fn label(n: usize, data: Vec<i32>) -> String {
    format!("{0:1$} {0:x} {n}", data.len(), width(n))
}

fn two(x: &i32, y: &i32) -> i32 {
    *x + *y
}

fn counts(x: i32, y: i32, scale: &usize) {
    print!("{} {}", x, two(&x, &y));
    eprint!("{value:places$}", value = y, places = width(*scale));
    eprintln!("{:?}", two(&x, &y));
}

fn move_in(s: String) -> usize {
    s.len()
}

fn reuse(mut s: String) {
    println!("{}", move_in(s));
    s = String::from("new");
    println!("{s}");
}

fn raw(café: String) {
    std::println!(
        r#"☕ {n} {café}"#,
        n = café.len(),
    );
}

fn advance(x: &mut i32, extra: i32) -> i32 {
    *x += extra;
    *x
}

fn totals(mut title: String, mut n: i32, extra: i32) {
    let r = &mut title;
    println!(
        "{} {} {}",
        r,
        two(&mut n, &extra),
        advance(&mut n, {
            let change = extra;
            change
        })
    );
    r.clear();
}
