fn main() {
    println!("{}", twc_api::openapi().to_pretty_json().unwrap());
}
