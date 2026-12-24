use rust_convex::Client;
use rust_convex_consumer::convex_api::channels;

async fn call(client: &Client) {
    let _ = client.query(&channels::Create { name: "general".to_owned() }).await;
}

fn main() {}
