#![allow(unused)]

fn join(a: &mut Vec<String>, b: &mut Vec<String>) {
    a.append(b);
}

fn increase(n: usize, change: usize) -> usize {
    n + change
}

fn update(n: usize, change: usize) {
    let total = increase(n, change);
}

fn read(items: Vec<String>) {
    let n = items.len();
}

fn sum(n: usize, change: usize) {
    let total = increase(n + 1, {
        let extra = 2;
        change + extra
    });
}

fn receive(items: Vec<String>, count: &mut usize) {
    *count = items.len();
}

fn count(items: Vec<String>) -> usize {
    items.len()
}
