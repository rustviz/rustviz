#![allow(unused)]

fn same_title(first: String, second: String) -> bool {
    first == second
}

fn different_title(first: String, second: String) -> bool {
    (first != second)
}

fn pages(left: Vec<i32>, right: Vec<i32>) -> bool {
    left <= right
}

fn shelves(first: String, second: String) {
    let a = vec![&first];
    let b = vec![&second];
    let same = a == b;
    let result = vec![first, second];
}

fn two_pointers(first: &String, second: &String) -> bool {
    *first >= *second
}

fn before(first: String, second: String) {
    let earlier = (
        (first)
            <
            (second)
    );
    let keep = vec![first, second];
}

fn both_ways(a: String, b: String) {
    let results = vec![
        a == b,
        a != b,
        a < b,
        a <= b,
        a > b,
        a >= b,
    ];
    let names = vec![a, b];
}

fn same_name(a: String) {
    let same = a == a;
    let name = a;
}
