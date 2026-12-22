// 4^7 fields when they are counted one by one, and no reference in any.
// (Not more levels: a plugin without the bound must still come to an end.)
struct S0<T> { a: T }
struct S1<T> { a: S0<T>, b: S0<T>, c: S0<T>, d: S0<T> }
struct S2<T> { a: S1<T>, b: S1<T>, c: S1<T>, d: S1<T> }
struct S3<T> { a: S2<T>, b: S2<T>, c: S2<T>, d: S2<T> }
struct S4<T> { a: S3<T>, b: S3<T>, c: S3<T>, d: S3<T> }
struct S5<T> { a: S4<T>, b: S4<T>, c: S4<T>, d: S4<T> }
struct S6<T> { a: S5<T>, b: S5<T>, c: S5<T>, d: S5<T> }
struct S7<T> { a: S6<T>, b: S6<T>, c: S6<T>, d: S6<T> }

fn pass(value: Option<S7<String>>) -> Option<S7<String>> {
    let kept = value;
    let seen = &kept;
    println!("{}", seen.is_some());
    kept
}
