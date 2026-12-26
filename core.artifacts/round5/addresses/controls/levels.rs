fn f11_x(x:&String) {
    let h:&String = &x;
    drop(h);
}
fn f11_field(x:(&String,i32)) {
    let h:&String = &x.0;
    drop(h);
}
fn f11_item(x:[&String;1]) {
    let h:&String = &x[0];
    drop(h);
}
fn f12_x(x:&String) {
    let h:&String = &&x;
    drop(h);
}
fn f12_field(x:(&String,i32)) {
    let h:&String = &&x.0;
    drop(h);
}
fn f12_item(x:[&String;1]) {
    let h:&String = &&x[0];
    drop(h);
}
fn f13_x(x:&String) {
    let h:&String = &&&x;
    drop(h);
}
fn f13_field(x:(&String,i32)) {
    let h:&String = &&&x.0;
    drop(h);
}
fn f13_item(x:[&String;1]) {
    let h:&String = &&&x[0];
    drop(h);
}
fn f21_x(x:&&String) {
    let h:&String = &x;
    drop(h);
}
fn f21_field(x:(&&String,i32)) {
    let h:&String = &x.0;
    drop(h);
}
fn f21_item(x:[&&String;1]) {
    let h:&String = &x[0];
    drop(h);
}
fn f22_x(x:&&String) {
    let h:&String = &&x;
    drop(h);
}
fn f22_field(x:(&&String,i32)) {
    let h:&String = &&x.0;
    drop(h);
}
fn f22_item(x:[&&String;1]) {
    let h:&String = &&x[0];
    drop(h);
}
fn f23_x(x:&&String) {
    let h:&String = &&&x;
    drop(h);
}
fn f23_field(x:(&&String,i32)) {
    let h:&String = &&&x.0;
    drop(h);
}
fn f23_item(x:[&&String;1]) {
    let h:&String = &&&x[0];
    drop(h);
}
fn f31_x(x:&&&String) {
    let h:&String = &x;
    drop(h);
}
fn f31_field(x:(&&&String,i32)) {
    let h:&String = &x.0;
    drop(h);
}
fn f31_item(x:[&&&String;1]) {
    let h:&String = &x[0];
    drop(h);
}
fn f32_x(x:&&&String) {
    let h:&String = &&x;
    drop(h);
}
fn f32_field(x:(&&&String,i32)) {
    let h:&String = &&x.0;
    drop(h);
}
fn f32_item(x:[&&&String;1]) {
    let h:&String = &&x[0];
    drop(h);
}
fn f33_x(x:&&&String) {
    let h:&String = &&&x;
    drop(h);
}
fn f33_field(x:(&&&String,i32)) {
    let h:&String = &&&x.0;
    drop(h);
}
fn f33_item(x:[&&&String;1]) {
    let h:&String = &&&x[0];
    drop(h);
}
fn keep11(z:&String) {
    let j:&String = &z;
    drop(j);
}
fn keep12(z:&String) {
    let j:&&String = &z;
    drop(j);
}
fn keep21(z:&String) {
    let j:&String = &&z;
    drop(j);
}
fn keep22(z:&String) {
    let j:&&String = &&z;
    drop(j);
}
fn keep23(z:&String) {
    let j:&&&String = &&z;
    drop(j);
}
fn keep31(z:&String) {
    let j:&String = &&&z;
    drop(j);
}
fn keep32(z:&String) {
    let j:&&String = &&&z;
    drop(j);
}
fn keep33(z:&String) {
    let j:&&&String = &&&z;
    drop(j);
}
fn keep34(z:&String) {
    let j:&&&&String = &&&z;
    drop(j);
}
