#![allow(unused)]

fn pages() {
    let pages = vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20];
}

fn page_numbers() {
    let pages = vec![1, 2, -3, (4), 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, {-16}];
}

fn grid() {
    let rows = vec![vec![1, 2, 3], vec![4, 5, 6], vec![7, 8, 9]];
}

fn books(a:String, b:String, c:String, d:String, e:String, f:String, g:String, h:String) {
    let books = vec![a, b, c, d, e, f, g, h];
}

fn letters(s: String) {
    let letters = vec![&s, &s, &s, &s, &s, &s, &s, &s, &s, &s, &s, &s, &s, &s, &s];
    let size = letters.len();
    let title = s;
}

fn sixteen(n: usize) {
    let lengths = vec![n, n, n, n, n, n, n, n, n, n, n, n, n, n, n, n];
}

fn sums(n: i32) {
    let sums = vec![n + 1, n + 2, n + 3, n + 4];
}

fn print_grid() {
    let rows = vec![vec![1, 2, 3], vec![4, 5, 6], vec![7, 8, 9]]; println!("{rows:?}");
}
