fn joined(select: bool, use_it: bool) {
    let a = String::new();
    let b = String::new();
    let v = if select { vec![&a] } else { vec![&b] };
    if use_it {
        drop(v);
    } else {
    }
}

fn main() {}
