fn direct(s: String) {
    println!("{}", s.len());
}

fn owned(s: String) {
    println!("{}", s.clone());
}

fn reference(s: String) {
    println!("{}", s.as_str());
}

fn whole(mut v: Vec<i32>) {
    println!("{:?}", v.pop());
}

fn calculation(s: String) {
    println!("{}", s.len() + 1);
}

fn indirect(r: &i32) {
    println!("{}", *r);
}

fn forward(n: i32) -> i32 {
    n
}

fn changed(mut n: i32) {
    println!("{} {}", forward(n + 1), forward({
        n = 2;
        n
    }));
}

fn last(n: i32) {
    println!("{:?}", forward(n + 1));
}

fn nested(n: i32) {
    println!("{}", forward({
        println!("{n}");
        n
    }));
}
