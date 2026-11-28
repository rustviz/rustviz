fn shared(xs: &mut [i32], ys: &mut [i32]) {
    for by_ref in &*xs {
        println!("{by_ref}");
    }
    xs[0] = 1;
    for by_iter in xs.iter() {
        println!("{by_iter}");
    }
    xs[0] = 2;
    for (left, right) in xs.iter().zip(ys.iter()) {
        println!("{left} {right}");
    }
    xs[0] = 3;
    ys[0] = 3;
    for (index, enumerated) in xs.iter().enumerate() {
        println!("{index} {enumerated}");
    }
    xs[0] = 4;
}

fn exclusive(xs: &mut [i32], ys: &mut [i32], stop: bool, skip: bool) {
    for by_mut in xs.iter_mut() {
        *by_mut += 1;
    }
    xs[0] = 1;
    for outer in xs.iter_mut() {
        for inner in ys.iter_mut() {
            *outer += *inner;
        }
    }
    xs[0] = 2;
    ys[0] = 2;
    for item in xs.iter_mut() {
        if stop {
            *item += 1;
            xs[0] = 3;
            break;
        }
        if skip {
            *item += 2;
            continue;
        }
        *item += 3;
    }
    xs[0] = 4;
}

fn main() {
    let mut xs = [0, 1];
    let mut ys = [2, 3];
    shared(&mut xs, &mut ys);
    exclusive(&mut xs, &mut ys, false, true);
    owned();
    another_holder();
}

fn owned() {
    let mut xs = [0, 1];
    for owned_item in &xs {
        println!("{}", *owned_item);
    }
    xs[0] = 5;
    println!("{}", xs[0]);
}

fn another_holder() {
    let mut values = [0, 1];
    let saved = &values;
    for element in &values {
        println!("{element}");
    }
    println!("{}", saved[0]);
    values[0] = 6;
    println!("{}", values[0]);
}

fn borrowed_result(r: &mut Result<i32, ()>, mut result: Result<i32, ()>) {
    for shared_item in &*r {
        println!("{shared_item}");
    }
    *r = Ok(2);
    for mutable_item in &mut result {
        *mutable_item += 1;
    }
    result = Ok(3);
    println!("{result:?}");
}

struct Pair {
    items: Vec<i32>,
    other: String,
}

fn partially_moved(mut pair: Pair) {
    drop(pair.other);
    for item in &pair.items {
        println!("{item}");
    }
    pair.items.push(2);
}

fn same_row(mut words: Vec<String>, leave: bool) {
    for word in &words {
        if leave { println!("{}", word.len()); words.push(String::new()); break; }
        println!("{word}");
    }
}
