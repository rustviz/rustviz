// fx1: the intU10 follow-ups, one program.
// 1. `let [a, .., c] = *b;` moves only elements 0 and 2 out of the Box's
//    array; the Box and element 1 are still dropped at the end of the
//    function. The same for a tuple and a struct taken apart through `*b`.
// 2. `again.0 = &n` stores a new loan of n; `item` holds the older one.
// 3. `u + &v` as a function's tail: the caller receives the result of the
//    expression, not a value named `+`.
// 4. `&s1` where a `&str` is wanted is a deref coercion, no call the
//    student wrote; `v[0]` borrows the vector for the index expression.
// 5. `f()` calls a closure: the result is what `f` returns.
struct Token(String);
struct Pair { left: Token, right: Token }
struct LoanMaker<'a>(&'a i32);
impl<'a> IntoIterator for &mut LoanMaker<'a> {
    type Item = &'a i32;
    type IntoIter = std::iter::Once<Self::Item>;
    fn into_iter(self) -> Self::IntoIter { std::iter::once(self.0) }
}
struct Holder<'a> { name: &'a str }

fn slice_through_box(b: Box<[Token; 3]>) {
    let [first, .., last] = *b;
    drop(first);
    drop(last);
}
fn tuple_through_box(b: Box<(Token, Token)>) {
    let (x, _) = *b;
    drop(x);
}
fn struct_through_box(b: Box<Pair>) {
    let Pair { left, .. } = *b;
    drop(left);
}
fn older_reference() {
    let n = 1;
    let mut maker = LoanMaker(&n);
    for item in &mut maker {
        let again = &mut maker;
        again.0 = &n;
        println!("{item}");
    }
}
fn shout(u: String, v: String) -> String {
    u + &v
}
fn coerced_and_indexed() {
    let s1 = String::from("hi");
    let h = Holder { name: &s1 };
    let v = vec![String::from("a")];
    let first = v[0].len();
    println!("{} {}", h.name, first);
}
fn closure_result() {
    let s = String::from("a");
    let f = move || s;
    let r = f();
    println!("{r}");
}
fn main() {
    slice_through_box(Box::new([Token(String::new()), Token(String::new()), Token(String::new())]));
    tuple_through_box(Box::new((Token(String::new()), Token(String::new()))));
    struct_through_box(Box::new(Pair { left: Token(String::new()), right: Token(String::new()) }));
    older_reference();
    println!("{}", shout(String::from("x"), String::from("y")));
    coerced_and_indexed();
    closure_result();
}
