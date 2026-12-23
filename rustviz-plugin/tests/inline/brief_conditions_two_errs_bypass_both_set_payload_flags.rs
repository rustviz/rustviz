fn unwrap_either(pair: (Result<String, u8>, Result<String, u8>)) -> String {
    let ((Ok(s), Err(_)) | (Err(_), Ok(s))) = pair else {
        return format!("{:?}", pair);
    };
    s
}
