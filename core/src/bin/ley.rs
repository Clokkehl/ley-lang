//! `ley` (Rust core): run a project. Same output as the Python tool for what is ported so far.
//!   ley run PROJECT [--seed N] [--choices 1,2,3] [--transcript]
use ley_core::exec::*;
use ley_core::interp::*;
use ley_core::project::load_project;

fn main() {
    std::process::exit(real_main());
}

fn real_main() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(|s| s.as_str()) != Some("run") || args.len() < 2 {
        eprintln!("usage: ley run PROJECT [--seed N] [--choices 1,2,3] [--transcript]");
        return 2;
    }
    let project = &args[1];
    let (mut seed, mut choices, mut transcript) = (None, None, false);
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--seed" => { seed = args.get(i + 1).and_then(|s| s.parse::<i64>().ok()); i += 1; }
            "--choices" => { choices = args.get(i + 1).cloned(); i += 1; }
            "--transcript" => transcript = true,
            other => { eprintln!("unknown option {}", other); return 2; }
        }
        i += 1;
    }
    let (mut cfg, items) = match load_project(project) {
        Ok(x) => x,
        Err(e) => { eprintln!("error: {}", e); return 2; }
    };
    if let Some(s) = seed {
        cfg.seed = s;
    }
    let mut g = match Game::new(cfg, items) {
        Ok(g) => g,
        Err(e) => { eprintln!("error: {}", e); return 2; }
    };
    if let Some(c) = choices {
        g.chooser = Chooser::Scripted(c.split(',').filter_map(|x| x.trim().parse().ok()).collect(), 0);
    }
    g.echo = !transcript;
    let r = g.run();
    if transcript {
        if let Err(e) = &r {
            eprintln!("error: {}", e);
            return 2;
        }
        let ending = match &g.ending { Some(e) => ley_core::interp::pyrepr_str(e), None => "None".into() };
        println!("{}", g.out.join("\n"));
        println!("[stop={} ending={} scenes={}]", g.stop.clone().unwrap_or("None".into()), ending, g.scene_count);
        return 0;
    }
    if let Err(e) = r {
        eprintln!("error: {}", e);
        return 2;
    }
    println!("\n[{}] ending: {}  ticks: {}  scenes: {}", g.stop.clone().unwrap_or("None".into()), g.ending.clone().unwrap_or("None".into()), g.tick_no, g.scene_count);
    for ((code, msg), n) in &g.warnings {
        println!("  {}: {} (x{})", code, msg, n);
    }
    0
}
