fn one(a: &String) -> usize {
    let mut r = a;
    r = r;
    r.len()
}
fn pick<'a>(a: &'a String,b: &'a String,c:bool) -> usize {
    let mut r = a;
    r = if c { r } else { &*b };
    r.len()
}
fn part<'a>(a: &'a String,b: &'a String) -> usize {
    let mut r = (a,b);
    r.0 = r.0;
    (r.0,r.1) = (r.1,r.0);
    r.1.len()
}
fn changed<'a>(a: &'a String,b: &'a String) -> usize {
    let mut r = a;
    let n;
    (r,n) = (r,{r=b; r.len()});
    n + r.len()
}
fn changed_address<'a>(a: &'a String,b: &'a String) -> usize {
    let mut p = [a,b];
    let mut i = 0;
    p[{i=1; i}] = p[i];
    p[1].len()
}
