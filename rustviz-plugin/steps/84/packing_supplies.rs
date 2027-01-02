#![allow(unused)]

fn three(first: bool, second: bool) {
    let three = vec![if first { if second { 0 } else { 1 } } else { 2 }];
    println!("{three:?}");
}

fn combined(first: bool, second: bool) {
    let pairs = vec![if first { vec![1] } else { vec![2,3] }, vec![if second { 4 } else { 5 }]];
    println!("{pairs:?}");
}

fn all_scores(first: bool, second: bool) {
    let scores = vec![vec![if first { 1 } else { 2 }],vec![if second { 3 } else { 4 }]];
    println!("{scores:?}");
}

fn some_titles(first: bool, red: String, blue: String) {
    let titles = vec![if first { Some(&red) } else { Some(&blue) }];
    println!("{titles:?}");
}

fn first_title(first: bool, red: String, blue: String) {
    let titles = vec![if first { vec![&red] } else { vec![&blue] }];
    println!("{titles:?}");
}

fn use_either(first: bool, mut red: String, mut blue: String) {
    let titles = vec![if first { &mut red } else { &mut blue }];
    println!("{titles:?}");
}

fn saved_names(first: bool, mut red: String, mut blue: String) {
    let r = &mut red;
    let b = &mut blue;
    let titles = vec![if first { r } else { b }];
    println!("{titles:?}");
}

fn with_count(first: bool, n: usize, red: String, blue: String) {
    let two = vec![if first { &red } else { &blue }; if first { n } else { 2 }];
    println!("{two:?}");
}

fn after_reading_both(first: bool, red: String, blue: String) {
    let r = &red;
    let b = &blue;
    let two = vec![if first { r } else { b }, {
        let n = red.len();
        &red
    }];
    println!("{two:?}");
}

fn two_flags(a: bool, b: bool, c: bool) -> Vec<bool> {
    vec![
        if a { b && c } else { b || !c },
        b && c,
    ]
}

fn repeat_word(a: bool, b: bool) -> Vec<String> {
    vec![if a { String::from("Heidi") } else { String::new() }; if b { 2 } else { 3 }]
}

fn score(a: bool, b: bool) -> bool {
    a && !vec![if b { 1 } else { 2 }].is_empty()
}

fn another_score(a: bool, b: bool) -> bool {
    vec![if a { 1 } else { 2 }].len() > 0 || b
}

fn print_a_word(first: bool, red: String, blue: String) {
    println!("{:?}", vec![if first { &red } else { &blue }]);
}

fn selected_line(first: bool, second: bool, red: String, blue: String) -> usize {
    if first {
        vec![if second { &red } else { &blue }].len()
    } else {
        0
    }
}
