use rust_convex::Id;
use rust_convex_consumer::convex_api::{messages, tables};

fn main() {
    let message: Id<tables::Messages> = Id::new_unchecked("m1");
    let _ = messages::List { channel_id: message };
}
