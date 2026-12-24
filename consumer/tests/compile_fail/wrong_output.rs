use rust_convex::{Client, Id};
use rust_convex_consumer::convex_api::{channels, tables};

async fn call(client: &Client) {
    let _: Result<Id<tables::Messages>, _> =
        client.mutation(&channels::Create { name: "general".to_owned() }).await;
}

fn main() {}
