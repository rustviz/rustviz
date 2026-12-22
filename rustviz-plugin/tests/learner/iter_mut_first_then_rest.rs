fn main() {
    let mut lamps = vec![false, false, true];
    let mut each = lamps.iter_mut();
    if let Some(first) = each.next() {
        *first = true;
    }
    for lamp in each {
        *lamp = !*lamp;
    }
    let on = lamps.iter().filter(|lamp| **lamp).count();
    println!("{on} on: {lamps:?}");
}
