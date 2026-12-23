fn fill(v: &mut Vec<i32>) {
    let w = &mut *v;
    w.push(1);
    v.push(2);
    let n = &v[0];
    println!("{n}");
    v.clear();
}
