#![allow(unused)]

fn count_colors() {
    let count = vec!["red", "green", "blue"].len();
    println!("{count}");
}

fn title_length(name: String) {
    let count = name.clone().len();
    let title = name;
}

fn matching(a: String) {
    let same = a == String::from("Sea");
}

fn two_lists(a: String, b: String) {
    let same = vec![a] == vec![b];
}

fn later_use(a: String, b: String) {
    let choice = vec![&a, &b].pop();
    let answer = choice.is_some();
    let books = vec![a, b];
}

fn another_title(mut a: String, mut b: String) {
    vec![&a].push({
        let len = b.len();
        &b
    });
    let books = vec![a, b];
}

fn last_title(mut a: String, mut b: String) {
    let last = vec![&mut a, &mut b].pop();
    let answer = last.is_some();
    let books = vec![a, b];
}

fn next_pages(a: String) {
    let count = vec![
        a.clone()
    ]
    .len()
    ;
}

fn last_score(n: usize) {
    let present = Some(n).is_some();
}

fn two_calls(a: String) {
    let n = vec![a].pop().unwrap().len();
}

fn discarding(a: String) {
    vec![a].pop();
}

fn show_length(a: String) {
    println!("{}", vec![a].len());
}

fn label(a: String) {
    let full = format!("Title {a}").len();
}

fn next_chapter(a: String, b: String) {
    let result = {
        vec![a].push(b)
    };
    println!("{result:?}");
}

fn finish(a: String, b: String) {
    vec![a].push(b)
}

fn answer(a: String, b: String) -> usize {
    vec![a, b].len()
}

fn borrowed_length(a: String) {
    let n = {
        let title = a;
        vec![&title].len()
    };
}

fn two_counts(a: String, b: String) {
    let size = a.clone().len() + {
        vec![b].len()
    };
}

fn remaining(n:i32, a:String) {
    let result = (vec![a].len(), Some(n).is_none());
}

fn last_name(a:String, b:String) {
    println!("{:?}", vec![&a, &b].pop());
    let shelf = vec![a, b];
}

fn last_book(a: String) {
    println!("{:?}", vec![a].pop());
}

fn no_name(n: i32) {
    vec![n].pop();
}

fn compact(a: String) { let done = {vec![a].clear()}; }

fn explicit(a: String) { return vec![a].clear() }

fn implicit(a: String) { let done = {vec![a].clear();}; }
