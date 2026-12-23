        fn show(_: &String){}
        fn main(){
            let s=String::from("s");
            let r=&s;
            show(r);
            show(r);
            drop(s);
        }
    
