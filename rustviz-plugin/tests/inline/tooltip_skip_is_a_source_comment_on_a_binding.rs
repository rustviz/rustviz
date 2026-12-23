fn main(){
    let marker = String::from("// rustviz: skip");
    let other = marker; /* // rustviz: skip */
    let q = String::new(); // rustviz: skip
    drop(other);
}
