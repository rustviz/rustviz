fn consume(x: &mut Vec<String>, y: &mut Vec<String>, flag: bool) {
    let again = &mut *x;
    let pointers = 'done: loop {
        if flag { break 'done vec![&mut *again]; }
        break 'done vec![&mut *y];
    };
    let mut pointers = pointers;
    pointers[0].push(String::new());
    again.clear();
    y.clear();
}
