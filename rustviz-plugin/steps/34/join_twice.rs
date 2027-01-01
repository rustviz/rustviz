#![allow(unused)]

fn nested() {
    let n = if false {
        if true {
            1
        } else {
            2
        }
    } else {
        3
    };
}
