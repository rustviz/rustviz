pub fn first_score(flag: bool) {
    let scores = vec![if flag { 1 } else { 2 }];
    println!("{}", scores.len());
}

pub fn repeat_a_score(flag: bool) {
    let _scores = vec![match flag { true => 1, false => 2 }; 2];
}

pub fn set_the_title(flag: bool, title: String) {
    println!("{}", flag && {
        drop(title);
        true
    });
}

pub fn count_some(flag: bool, pages: Option<i32>) {
    eprintln!("{}", flag || { if let Some(n) = pages { n > 0 } else { false } });
}

pub fn another_result(a: i32, b: i32) -> bool {
    a > 0 && b > 0
}
