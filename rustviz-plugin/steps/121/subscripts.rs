fn shadow(names: Vec<String>) {
    let i = 0;
    let first = &names[i];
    {
        let i = 1;
        println!("{i}");
    }
    println!("{first}");
}

fn bounds(s: String) {
    let mut i = 0;
    let start = &s[i..i + 1];
    i += 1;
    println!("{i} {start}");
}

fn base<'a>(mut word: &'a str, other: &'a str) {
    let t = &word[..1];
    word = other;
    println!("{word} {t}");
}

fn branches(c: bool, names: Vec<i32>) {
    let i = 0;
    let first = if c {
        let i = 1;
        &names[i]
    } else {
        &names[i]
    };
    let value = *first;
    println!("{value}");
}

fn later(c: bool, names: Vec<i32>) {
    let mut i = 0;
    let first = &names[i];
    if c {
        i = 1;
    } else {
        println!("{first}");
    }
    println!("{i} {first}");
}

fn inc(n: &mut usize) {
    *n += 1;
}

fn pointer(names: Vec<String>) {
    let mut i = 0;
    let first = &names[i];
    let p = &mut i;
    inc(p);
    println!("{first}");
}

fn store(names: Vec<i32>) {
    let mut i = 0;
    let p = &mut i;
    let r = &*p;
    let first = &names[*r];
    *p = 1;
    println!("{p} {first}");
}

fn holder(mut a: Vec<String>, mut b: Vec<String>) {
    let mut i = 0;
    let mut m = &mut a;
    let first = &m[i];
    i = 1;
    m = &mut b;
    println!("{i} {first} {m:?}");
}

fn inline(names: Vec<i32>, c: bool) {
    let i = 0;
    let first = if c { &names[i] } else { let i = 1; &names[i] };
    let n = *first;
    println!("{n}");
}

fn future(mut a: Vec<String>, b: Vec<String>) {
    let mut m = &a;
    let first = &m[0];
    m = &b;
    a.push(String::from("one"));
    println!("{m:?}");
}

fn step(i: &mut usize) -> usize {
    *i += 1;
    *i
}

fn key(names: Vec<i32>, s: String) {
    let mut i = 0;
    let first = &names[step(&mut i)];
    let next = &names[s.len()];
    println!("{first} {next} {i}");
}

fn choose() -> usize { 0 }

fn shadow_call(names: Vec<i32>) {
    let first = &names[choose()];
    let choose = 1;
    println!("{first} {choose}");
}
