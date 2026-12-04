fn main() {
    let outer = String::from("o");
    for i in 0..2 {
        let s = String::from("a");
        let n = i + 1;
        let r = &s;
        println!("{} {} {}", r, n, outer);
    }
    let mut k = 0;
    while k < 2 {
        let t = String::from("b");
        let q = 5;
        k += q;
        for _j in 0..1 {
            let u = String::from("c");
            println!("{}", u);
        }
        println!("{}", t);
    }
    loop {
        let w = String::from("w");
        if w.len() > 0 { break; }
    }
}

// A local of a branch or of a block with more code after it does not end the pass.
fn nested(c: bool, v: Vec<i32>) {
    for x in v {
        if c {
            let a = String::from("a");
            println!("{}", a);
        }
        {
            let b = String::from("b");
            println!("{}", b);
        }
        println!("{}", x);
        if x > 3 { continue; }
        let d = String::from("d");
        println!("{}", d);
    }
}
