use std::vec as empty;

fn look(v: &Vec<i32>) {}

fn which(n: u8) {
    match n {
        0 => {
            let a: Vec<i32> = empty![];
            look(&a);
        }
        1 => {
            let b: Vec<i32> = vec![ /* empty */ ];
            let c = b;
        }
        _ => {}
    }
    let d: Vec<i32> = std::vec![];
    look(&d);
}

fn saved(c: bool, full: Vec<i32>) -> Vec<i32> {
    if c {
        let bag: Vec<i32> = vec![];
        bag
    } else {
        full
    }
}

fn accept(v: Vec<i32>) {}

fn requested(c: bool, v: Vec<i32>) {
    let spare = vec![];
    accept(if c { v } else { spare });
}
