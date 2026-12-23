fn consume(x: &mut Vec<String>, y: &mut Vec<String>, flag: bool) {
    let again = &mut *x;
    let items = 'done: loop {
        if flag { break 'done vec![&mut *again]; }
        break 'done vec![&mut *y];
    };
    let mut items = items;
    items[0].push(String::new());
    again.clear();
    y.clear();
}
