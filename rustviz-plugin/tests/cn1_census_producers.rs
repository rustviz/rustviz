// cx-rv3-cn1: statements the contract census found stated nowhere, each
// from its producer: a macro's value passed into a call, the loan a call
// took that ends where the pattern doesn't match, a tuple's parts moved
// only where each field goes, a hand-off naming who keeps the loan, a
// borrowed temporary named by its creator, a closure's captures on its
// lanes, a `let … else` binding keeping its call's loan, and a call's
// result bound to a variable of the same name.

fn take(v: Vec<i32>) -> usize { v.len() }

fn make() -> String { String::from("t") }

fn macro_into_call() {
    let n = take(vec![1, 2]);
    println!("{}", n);
}

fn else_end(v: Vec<i32>) {
    if let Some(y) = v.get(1) {
        println!("{}", y);
    }
}

fn tuple_parts(x: String, y: String, left: String, right: String) {
    let (s, t) = (x, y);
    println!("{} {}", s, t);
    drop((left, right).0);
}

fn hand_off(a: String, b: String) {
    let pair = Some((&a, &b));
    let Some((p, q)) = pair else { panic!() };
    println!("{} {}", p, q);
}

fn temporary() {
    let r = &make();
    println!("{}", r);
}

fn closure_lane(s: String, flag: bool) {
    let c = move || drop(s);
    if flag {
        c();
    }
}

fn let_else_keeper(v: Vec<String>) {
    let Some(x) = v.first() else {
        return;
    };
    println!("{}", x);
}

fn same_name(v: Vec<i32>) {
    let len = v.len();
    println!("{}", len);
}

fn main() {
    macro_into_call();
    else_end(vec![1]);
    tuple_parts(String::new(), String::new(), String::new(), String::new());
    hand_off(String::new(), String::new());
    temporary();
    closure_lane(String::new(), true);
    let_else_keeper(Vec::new());
    same_name(Vec::new());
}
