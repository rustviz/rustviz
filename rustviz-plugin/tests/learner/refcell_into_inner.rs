use std::cell::RefCell;

fn finish(log: RefCell<Vec<String>>, keep: bool) -> Vec<String> {
    log.borrow_mut().push(String::from("done"));
    if !keep {
        return Vec::new();
    }
    log.into_inner()
}

fn main() {
    let log = RefCell::new(Vec::new());
    log.borrow_mut().push(String::from("start"));
    let lines = finish(log, true);
    println!("{:?}", lines);
}
