fn by_value(v:Vec<String>,a:[String;2],x:Vec<i32>,b:[i32;2]) {
    let _n=&v[0];
    let _m=&a[1];
    let (_l,_t)=(x[0],b[1]);
}
fn borrowed(v:&Vec<String>,a:&[String;2],x:&Vec<i32>,b:&[i32;2]) {
    let _n=&v[0];
    let _m=&a[1];
    let (_l,_t)=(x[0],b[1]);
}
fn slices(a:&[String], b:&mut [i32], c:&mut [String]) {
    let _m=&a[0];
    b[0]+=1;
    c[0].clear();
}
fn generic<T: Copy,U>(a:&Vec<T>,b:&[U],c:Vec<U>) {
    let _k=a[0];
    let _w=&b[0];
    let _t=&c[0];
}
struct B { names: Vec<String>, n: Vec<u32> }
fn fields(b:B) {
    let _w=&b.names[0];
    let _k=b.n[0];
}
mod local { struct Vec<T>(T);
fn own_type(v:Vec<String>) { let _n=v.0; } }
