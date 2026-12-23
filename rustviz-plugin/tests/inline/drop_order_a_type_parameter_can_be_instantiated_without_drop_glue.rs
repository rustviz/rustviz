fn get<T>(x: &mut (i32, T)) -> &mut (i32, T) { x }
fn f<T>(c: &mut (i32, T), next: T) {
    get(c).1 = next;
}
