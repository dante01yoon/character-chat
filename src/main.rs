use std::{path::{Path, PathBuf}, sync::Arc};

use anyhow::{Context, Result, bail};
use storyajar::{art, author, config, connect, eval, get, lang::{LANGS, Lang}, model::*, pack, schema::World, server, store};
use serde_json::{Value, json};

const HELP: &str = "Usage: storyajar [command]
  serve                                     start the server (also the default)
  connect [name]                            save a key for a service without showing it, or see which ones there are
  make <new name> <text file> [--adventure]   write a world from a text
  make <existing world> --events            add events to a world that has none
  export <world> [file.zip] [--story <id>]  put a world and its pictures in one file to share, and a played story if you say so
  import <address or file.zip>              add a shared world, from https://storyajar.com/stories or from a file
  eval <world> [--runs 3] [--only name] [--show]   test a world with a real model
  recall <world> [--runs 1] [--budget 12000] [--held]   measure memory over a long record
  doctor [--image]                          check that the plugged-in models and storage keep their contract";

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str);
    let flag = |x: &str| args.iter().any(|a| a == x);
    let value = |x: &str| args.iter().position(|a| a == x).and_then(|i| arg(i + 1));
    if flag("--help") { println!("{HELP}"); return Ok(()); }
    if arg(0) == Some("connect") { return connect::connect(arg(1)).await; } // it needs no stories
    let root = root()?;
    let worlds = root.join("worlds");
    if !worlds.is_dir() { bail!("There is no worlds folder: {}\nRun this in the StoryAjar folder, or point ROOT at it.", worlds.display()); }
    match arg(0).unwrap_or("serve") {
        "serve" => serve(&root).await,
        "make" => make(&root, arg(1), arg(2), flag("--adventure")).await,
        "export" => {
            let id = arg(1).context(HELP)?;
            open(&worlds, id)?;
            let story = match value("--story") { Some(s) => Some(store::read(&config::load(&root)?.storage.read(s).await?.context("There is no such story.")?)?), None => None };
            if story.as_ref().is_some_and(|g| g.from.as_deref() != Some(id)) { bail!("That story belongs to another world."); }
            let file = arg(2).filter(|x| !x.starts_with("--")).map_or(format!("{id}.zip"), str::to_string);
            if Path::new(&file).exists() { bail!("Already exists: {file}"); }
            std::fs::write(&file, pack::pack(&worlds.join(id), story.as_ref())?)?;
            println!("Wrote {file}. It holds the whole world, hidden facts included{}.", if story.is_some() { ", and everything said in that story" } else { "" });
            Ok(())
        }
        "import" => {
            let from = arg(1).context(HELP)?;
            let data = if from.contains("://") { stories()?.fetch(from).await? } else { std::fs::read(from).with_context(|| format!("Could not read {from}"))? };
            let (id, w, story) = pack::unpack(&worlds, &data)?;
            println!("Added \"{}\" as {id}.", w.title);
            if let Some(g) = story { println!("A played story came with it: {}", store::Store::new(config::load(&root)?.storage, worlds).add(g).await?.id); }
            Ok(())
        }
        "doctor" => doctor(&root, flag("--image")).await,
        "eval" => {
            let id = arg(1).context(HELP)?;
            let plugged = config::load(&root)?;
            let good = eval::run_all(&worlds.join(id), &open(&worlds, id)?, plugged.text, plugged.budget, value("--runs").unwrap_or("1").parse()?, value("--only"), flag("--show")).await?;
            end(good).await
        }
        "recall" => {
            let good = eval::recall(&worlds.join(arg(1).context(HELP)?), config::load(&root)?.text, value("--runs").unwrap_or("1").parse()?, value("--budget").unwrap_or("12000").parse()?, flag("--held"), flag("--show")).await?;
            end(good).await
        }
        _ => { println!("{HELP}"); Ok(()) }
    }
}

/// ROOT, or the folder the program is in, or this one. A downloaded StoryAjar keeps its stories and saves together wherever it is started from.
fn root() -> Result<PathBuf> {
    if let Some(x) = std::env::var_os("ROOT") { return Ok(x.into()); }
    let here = std::env::current_dir()?;
    let own = std::env::current_exe().into_iter().flat_map(|x| [Some(x.clone()), x.canonicalize().ok()]).flatten().filter_map(|x| x.parent().map(Path::to_path_buf)); // a link to it may be on the PATH
    Ok(own.chain([here.clone()]).find(|x| x.join("worlds").is_dir()).unwrap_or(here))
}
/// The language of the terminal, if it is one of ours.
fn terminal() -> &'static Lang {
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|x| !x.is_empty())).and_then(|x| Lang::get(x.get(..2)?)).unwrap_or(&LANGS[0])
}

fn stories() -> Result<get::Stories> { get::Stories::new(&std::env::var("STORIES").unwrap_or(get::HOME.into())) }

fn open(worlds: &Path, id: &str) -> Result<World> {
    let all = store::worlds(worlds, None)?;
    let names: Vec<String> = all.iter().map(|w| w.id.clone()).collect();
    all.into_iter().find(|w| w.id == id).with_context(|| format!("There is no such world. Worlds here: {}", names.join(", ")))?.world.map_err(|e| anyhow::anyhow!("The world has problems.\n{}", e.join("\n")))
}

async fn serve(root: &Path) -> Result<()> {
    let list = |k: &str| std::env::var(k).unwrap_or_default().split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect::<Vec<_>>();
    let plugged = Arc::new(config::load(root)?);
    let port = std::env::var("PORT").ok().map(|x| x.parse().context("PORT must be a number")).transpose()?.unwrap_or(4317);
    let default = config::Choice { id: "default".into(), name: plugged.name.clone(), group: "Default".into(), model: plugged.text.clone(), budget: plugged.budget, more: false };
    let (finder, page) = (plugged.clone(), plugged.clone());
    let (port, run) = server::serve(server::Options {
        models: Box::new(move || { let p = finder.clone(); Box::pin(async move { p.models().await }) }), default,
        connections: Box::new(move |again| { let p = page.clone(); Box::pin(async move { p.connections(again).await }) }),
        images: { let p = plugged.clone(); Box::new(move || { let p = p.clone(); Box::pin(async move { p.images().await }) }) }, image: plugged.image.clone(), worlds: root.join("worlds"), storage: plugged.storage.clone(),
        ui: std::env::var_os("UI").map(PathBuf::from).unwrap_or(root.join("ui")), hosts: list("HOSTS"), origins: list("ORIGINS"), stories: stories()?,
    }, port).await?;
    println!("http://127.0.0.1:{port}");
    let early = plugged.clone();
    tokio::spawn(async move { early.connections(false).await; }); // products take seconds to start, so it is known by the time a browser asks
    tokio::spawn(async move { if let Some(t) = plugged.text.trouble().await { let l = terminal(); eprintln!("\n{}\n{}", t.say(l), l.say("model_meanwhile", &[("page", &l.word("models_page"))])); } });
    run.await
}

async fn make(root: &Path, id: Option<&str>, file: Option<&str>, adventure: bool) -> Result<()> {
    let (Some(id), Some(file)) = (id, file) else { bail!("{HELP}") };
    let model = config::load(root)?.text;
    let dir = root.join("worlds").join(id);
    if file == "--events" {
        let w = open(&root.join("worlds"), id)?;
        if !w.events.is_empty() { bail!("It already has events."); }
        println!("Writing events. This can take a few minutes.");
        let w = author::add_events(&w, &*model).await?;
        author::save(&dir, &w)?;
        println!("Added {} events to \"{}\".", w.events.len(), w.title);
        return Ok(());
    }
    if !id.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') || id.starts_with(['-', '_']) || id.is_empty() || id.chars().count() > 40 { bail!("A name starts with a letter or digit and has at most 40 letters, digits, - or _."); }
    if dir.join("world.json").exists() { bail!("Already exists: {}", dir.display()); }
    let text = std::fs::read_to_string(file).with_context(|| format!("Could not read {file}"))?;
    println!("Writing the world. This takes a few minutes, longer with a model on your own computer.");
    let w = author::make(&text, adventure, &*model).await?;
    author::save(&dir, &w)?;
    println!("Made \"{}\": {} characters, {} places, {} facts, {} events\nTest it: storyajar eval {id}", w.title, w.characters.len(), w.places.len(), w.facts.len(), w.events.len());
    Ok(())
}

/// A product that was just used gets the moment it needs to end, so that its folder with the story text goes too.
async fn end(good: bool) -> ! {
    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
    std::process::exit(if good { 0 } else { 1 })
}

async fn doctor(root: &Path, image: bool) -> Result<()> {
    let c = config::load(root)?;
    let schema = json!({ "type": "object", "properties": { "mood": { "type": "string", "enum": ["sunny", "rain"] }, "count": { "type": "integer" } }, "required": ["mood", "count"], "additionalProperties": false });
    let show = |name: &str, r: Result<String>| match r { Ok(x) => { println!("ok    {name}  {x}"); true } Err(e) => { println!("FAIL  {name}\n      {e:#}"); false } };
    let act = async {
        let out = std::sync::Mutex::new((String::new(), 0));
        let grow = |x: &str| { let mut o = out.lock().unwrap(); o.0 += x; o.1 += 1; };
        let mut call = Call::new(Role::Act, "You are the postmaster of an island. Answer in two sentences.", "It's really raining out there.");
        call.on_text = Some(&grow);
        let r = c.text.call(call).await?;
        let (text, n) = out.lock().unwrap().clone();
        if r.text.trim().is_empty() || text != r.text { bail!("The streamed pieces don't add up to the answer."); }
        Ok(if n == 1 { "Arrives in one piece, so the first letter shows up late on screen.".to_string() } else { format!("{n} pieces") })
    };
    let forms = futures::future::join_all([Role::Judge, Role::Review, Role::Note].map(|role| {
        let (c, schema) = (&c, schema.clone());
        async move {
            let r = c.text.call(Call::new(role, "Output JSON only.", "It is raining and there are three umbrellas. Fill in mood and count.").json(schema)).await?;
            let v: Value = serde_json::from_str(&r.text)?;
            if !v["mood"].is_string() || !v["count"].is_i64() { bail!("Wrong shape: {}", r.text); }
            Ok(String::new())
        }
    }));
    let keep = async { // there is no delete, so one fixed name leaves a single empty text behind
        let s = &c.storage;
        if s.read("doctor-missing").await?.is_some() { bail!("A session that doesn't exist must read as nothing."); }
        s.write("doctor", "one\n").await?;
        s.append("doctor", "two\n").await?;
        if s.read("doctor").await?.as_deref() != Some("one\ntwo\n") || !s.list().await?.iter().any(|x| x == "doctor") { bail!("The appended text or the listing is wrong."); }
        s.write("doctor", "").await?;
        Ok(String::new())
    };
    let picture = async {
        if !image { return None; }
        let Some(m) = &c.image else { return Some(Err(anyhow::anyhow!("No image model is connected."))) };
        let call = art::ImageCall { v: 1, kind: "portrait", prompt: "Appearance: a lighthouse keeper in a fur hat\nStyle: watercolour".into(), width: 1024, height: 1024, references: vec![] };
        Some(m.image.draw(&call).await.and_then(|b| art::kind_of(&b).map(|k| format!("{k} {:.1}MB", b.len() as f64 / 1e6)).context("Not a PNG, JPEG or WebP of at most 10 MB.")))
    };
    let mut ok = show("text: the model is there and signed in", c.text.trouble().await.map_or(Ok(String::new()), |t| Err(anyhow::anyhow!(t.say(terminal())))));
    let text = async { if ok { Some(tokio::join!(act, forms)) } else { None } };
    // draws nothing
    let pens = async { futures::future::join_all(c.image.iter().chain(&c.pens).map(|p| async move { (format!("image: {} is there. {}", p.name, p.note), p.image.trouble().await) })).await };
    let (t, k, p, pens) = tokio::join!(text, keep, picture, pens);
    if let Some((a, f)) = t {
        ok &= show("text: answers, and the pieces add up to the answer", a);
        for (role, r) in ["judge", "review", "note"].iter().zip(f) { ok &= show(&format!("text: {role} returns JSON of the right shape"), r); }
    }
    ok &= show("storage: writes, appends, replaces and lists", k);
    for (name, t) in pens { ok &= show(name.trim(), t.map_or(Ok(String::new()), |t| Err(anyhow::anyhow!(t.say(terminal()))))); }
    if let Some(p) = p { ok &= show("image: returns a PNG, JPEG or WebP", p); }
    end(ok).await
}
