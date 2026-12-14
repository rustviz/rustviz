struct H<'a> { r: &'a String }

pub fn looped(n: usize) {
    let a = String::from("a");
    let b = String::from("b");
    let mut hold = H { r: &a };
    let mut i = 0;
    loop { if i < n { hold = H { r: &b }; }
        i += 1;
        if i > 2 { break }
    }
    println!("{}", hold.r);
}
