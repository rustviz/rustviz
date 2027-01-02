#![allow(unused)]
fn selected(red: String, blue: String, index: usize, ready: bool) -> bool {
    let points = vec![3, 8];
    let books = vec![&red, &blue];
    let score = points[index];
    let title = books[index];
    let read = ready && score > points[0] && !title.is_empty();
    let first = red;
    read
}
fn first(points: Vec<usize>, book: String) -> usize {
    let books = vec![&book];
    let name = books[0];
    let count = points[0];
    count + name.len()
}
