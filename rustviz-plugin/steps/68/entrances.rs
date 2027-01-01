fn praise(name: String, mark: char) {
    let who = &name;
    let grade = &mark;
    match *grade {
        'A' => println!("Well done, {who}!"),
        _ => println!("Keep going"),
    }
}

fn other_order(name: String, mark: char) {
    let grade = &mark;
    let who = &name;
    match *grade {
        'A' => println!("Well done, {who}!"),
        _ => println!("Keep going"),
    }
}

fn two_players(a: i32, b: i32, c: bool) {
    let first = &a;
    let flag = &c;
    let second = &b;
    match *flag {
        true => println!("{first} and {second}"),
        false => {}
    }
}

fn only_one(n: i32, k: &mut u8) {
    let score = &n;
    let flag = &*k;
    if let 1 = *flag {
        println!("{score}");
    }
}

fn aside(k: u8, team: i32) {
    let t = &team;
    let mut x = k;
    let p = &mut x;
    let q = &*p;
    match *q {
        1 => println!("{t}"),
        2 => {}
        _ => {}
    }
}
