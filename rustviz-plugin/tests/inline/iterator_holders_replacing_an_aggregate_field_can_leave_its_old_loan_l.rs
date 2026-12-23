struct Part<'a> { r: &'a String }
struct Holder<'a> { inner: Part<'a>, n: i32 }
fn run(mut source: String, other: String) {
    let mut holder = Holder { inner: Part { r: &source }, n: 1 };
    let new_part = Part { r: &other };
    holder.inner = new_part;
    println!("{} {}", holder.inner.r, holder.n);
    source.push('!');
}
