fn two(x: Option<u32>, y: Option<u32>) -> Option<u32> {
    let x = x?;
    let y = y?;
    Some(x + y)
}

fn nested(k: u32) {
    let n;
    if k == 0 {
        return;
    } else if k == 1 {
        n = k;
    } else {
        return;
    }
    println!("{n}");
}
