use rust_convex_consumer::convex_api::messages;

fn main() {
    let _ = messages::Send { body: "Hello".to_owned() };
}
