#![allow(unused)]

fn later(a: String, b: String) {
    let shelf = vec![
        a,
        {
            let second = b;
            second
        },
    ];
    let n = shelf.len();
}

fn compare(old: &Vec<i32>, new: Vec<i32>) {}

fn waiting(mut old: Vec<i32>) {
    compare(&old, vec![
        1,
        {
            let k = 2;
            k
        },
    ]);
    old.clear();
}

fn refill(mut shelf: Vec<String>, book: String) {
    let early = &shelf;
    shelf = vec![book];
    let n = shelf.len();
}

fn repeated(a: String) {
    let names = vec![a; {
        let n = 3;
        n
    }];
}

fn drop_at_zero(a: String) {
    let names = vec![a; 0];
    let n = names.len();
}
