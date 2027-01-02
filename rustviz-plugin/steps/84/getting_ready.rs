#![allow(unused)]
fn titles(ready: bool, red: String, blue: String) {
    let r = &red;
    let b = &blue;
    let pair = vec![if ready {
        r
    } else {
        b
    }];
    println!("{pair:?}");
}
fn repeat_titles(ready: bool, red: String, blue: String) {
    let r = &red;
    let b = &blue;
    let pair = vec![if ready {
        r
    } else {
        b
    }; 2];
    println!("{pair:?}");
}
fn two_lists(ready: bool, red: String, blue: String) {
    let r = &red;
    let b = &blue;
    let pair = if ready {
        vec![r]
    } else {
        vec![b]
    };
    println!("{pair:?}");
}
fn more_titles(ready: bool, red: String, blue: String) {
    let titles = vec![&red, if ready {
        &blue
    } else {
        &red
    }];
    println!("{titles:?}");
}
fn several_titles(ready: bool, red: String, blue: String) {
    let titles = vec![if ready {
        &red
    } else {
        &blue
    }, {
        &red
    }];
    println!("{titles:?}");
}
fn one_title(ready: bool, red: String, blue: String) {
    let r = &red;
    let b = &blue;
    let titles = vec![match ready { true => r, false => b }];
}
