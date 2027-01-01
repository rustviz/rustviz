#![allow(unused)]

fn first() {
    if true {
        let n = if true {
            if false {}
            1
        } else {
            2
        };
    }
}

fn second() {
    if true {
        let n = if true {
            1
        } else {
            2
        };
    }
}
