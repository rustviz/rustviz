#![allow(unused)]

fn compare(first: &Vec<String>, other: Vec<String>) {}

fn waiting(mut bag: Vec<String>) {
    let r = &bag;
    compare(r, {
        let n = 1;
        vec![]
    });
    bag = vec![];
}

fn together(n: i32) -> (String, Vec<i32>, bool) {
    (format!("item {n}"), vec![], n != 0)
}

fn take(bags: Vec<Vec<()>>, count: usize) {}

fn deliver() {
    take(vec![], 0);
}

fn grouped(x: i32) -> Vec<i32> {
    (
        vec![
            // Empty, even with a comment!
        ]
    )
}
