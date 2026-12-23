fn f(b: Box<Box<[String;2]>>) -> (String,String) {
    let [x, y] = **b;
    (x,y)
}
