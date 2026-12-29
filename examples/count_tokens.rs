//! Your own model in Rust: a wrapper that prints how many tokens each job reads.
//! cargo run --example count_tokens
use std::{path::PathBuf, sync::Arc};

use anyhow::Result;
use storyajar::{config::Choice, model::*, server::{Options, serve}, store::Files, turn::BUDGET};
use futures::future::BoxFuture;

struct Counted(Claude);
impl Model for Counted {
    fn call<'a>(&'a self, call: Call<'a>) -> BoxFuture<'a, Result<Reply>> {
        Box::pin(async move {
            let role = call.role;
            let reply = self.0.call(call).await?;
            println!("{role:?}: {} tokens, {} of them from a cache", reply.tokens.total, reply.tokens.read);
            Ok(reply)
        })
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let default = Choice { id: "default".into(), name: "counted".into(), group: "Default".into(), model: Arc::new(Counted(Claude("claude-opus-5-6".into()))), budget: BUDGET, more: false };
    let all = vec![default.clone()];
    let (port, run) = serve(Options {
        models: Box::new(move || { let all = all.clone(); Box::pin(async move { all }) }),
        default, connections: Box::new(|_| Box::pin(async { vec![] })), images: Box::new(|| Box::pin(async { vec![] })), image: None, worlds: PathBuf::from("worlds"), storage: Arc::new(Files("sessions".into())),
        ui: PathBuf::from("ui"), hosts: vec![], origins: vec![], stories: storyajar::get::Stories::new(storyajar::get::HOME)?,
    }, 4317).await?;
    println!("http://127.0.0.1:{port}");
    run.await
}
