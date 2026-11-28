use std::collections::VecDeque;

fn moved_none() {
    let mut straight: Option<String> = None;
    let _old = straight;
    straight = Some(String::new());
    drop(straight);
}

fn maybe_moved_none(take: bool) {
    let mut joined: Option<String> = None;
    if take {
        drop(joined);
    }
    joined = Some(String::new());
    drop(joined);
}

fn indexed_deque(q: &mut VecDeque<String>, i: usize, s: String) {
    q[i] = s;
}

fn capture() {
    let mut s = String::from("apple");
    let c = || s.len();
    assert_eq!(c(), 5);
    s.clear();
}

fn first(s: &String) -> &str {
    s.as_str()
}

fn alternate(s: &String) -> &str {
    s.as_str()
}

fn overwritten_result(flag: bool, other: &str) {
    let s = String::from("first");
    let mut r = first(&s);
    if flag {
        r = other;
    }
    std::hint::black_box(r);
}

fn sibling_result(flag: bool, other: &str) {
    let s = String::from("second");
    let mut h = (first(&s), other);
    if flag {
        h.0 = other;
    }
    h.1 = alternate(&s);
    std::hint::black_box(&h);
}
