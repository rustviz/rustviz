fn main() {
    let x = 3;
    let y = String::new();
    let a = (|| x, || y.len(), || x, || y.len());
    let b = || (|| (|| x, || x), || y.len());
    std::hint::black_box((a,b));
}
