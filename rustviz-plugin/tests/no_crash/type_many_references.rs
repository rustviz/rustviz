// 4^5 fields, each a reference: more than are followed one by one.
// (Not more levels: a plugin without the bound must still come to an end.)
struct S0<T> { a: T }
struct S1<T> { a: S0<T>, b: S0<T>, c: S0<T>, d: S0<T> }
struct S2<T> { a: S1<T>, b: S1<T>, c: S1<T>, d: S1<T> }
struct S3<T> { a: S2<T>, b: S2<T>, c: S2<T>, d: S2<T> }
struct S4<T> { a: S3<T>, b: S3<T>, c: S3<T>, d: S3<T> }
struct S5<T> { a: S4<T>, b: S4<T>, c: S4<T>, d: S4<T> }

fn pass<'a>(value: Option<S5<&'a String>>) -> Option<S5<&'a String>> {
    let kept = value;
    kept
}
