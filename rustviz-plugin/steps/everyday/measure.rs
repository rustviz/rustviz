fn letters(s: String, mut v: Vec<String>) {
    v.push(s);
    println!("{}", v.len());
    v.clear();
}

fn again(mut v: Vec<usize>) {
    let old = &v;
    println!(
        "{:?} {:?}",
        old.len(),
        v.push(3)
    );
}

fn waiting(mut label: String, mut v: Vec<usize>) {
    let view = &label;
    println!(
        "{} {}",
        view,
        v.pop().unwrap_or({
            let n = v.len();
            n
        })
    );
    label.clear();
}

fn together(mut v: Vec<usize>) {
    println!("{} {}", v.len(), v.pop().unwrap_or(0));
}
