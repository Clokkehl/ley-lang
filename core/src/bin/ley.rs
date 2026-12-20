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
    if args.first().map(|s| s.as_str()) == Some("build-rules") && args.len() >= 2 {
        return match ley_core::setup::build_rules(&args[1]) {
            Ok(m) => {
                println!("{}", m);
                0
            }
            Err(e) => {
                eprintln!("error: {}", e);
                2
            }
        };
    }
    if args.first().map(|s| s.as_str()) == Some("fix") && args.len() >= 2 {
        return cmd_fix(&args);
    }
    if args.first().map(|s| s.as_str()) == Some("words") && args.len() >= 2 {
        return cmd_words(&args[1]);
    }
    if args.first().map(|s| s.as_str()) == Some("graph") && args.len() >= 2 {
        return cmd_graph(&args);
    }
    if args.first().map(|s| s.as_str()) == Some("format") && args.len() >= 2 {
        return cmd_format(&args);
    }
    if args.first().map(|s| s.as_str()) == Some("test") && args.len() >= 2 {
        return cmd_test(&args);
    }
    if args.first().map(|s| s.as_str()) != Some("run") || args.len() < 2 {
        eprintln!("usage: ley run PROJECT [--seed N] [--choices 1,2,3] [--transcript]\n       ley test PROJECT [--runs N]\n       ley format PROJECT [--check]\n       ley graph PROJECT [--out FILE]\n       ley words PROJECT\n       ley fix PROJECT [--check]\n       ley build-rules PROJECT");
        return 2;
    }
    let project = &args[1];
    let (mut seed, mut choices, mut transcript) = (None, None, false);
    let mut answers: Vec<String> = vec![];
    let mut sheet = false;
    let (mut play, mut save_to, mut load_from, mut force_load): (bool, Option<String>, Option<String>, bool) = (false, None, None, false);
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--seed" => { seed = args.get(i + 1).and_then(|s| s.parse::<i64>().ok()); i += 1; }
            "--choices" => { choices = args.get(i + 1).cloned(); i += 1; }
            "--answer" => { if let Some(x) = args.get(i + 1) { answers.push(x.clone()); } i += 1; }
            "--transcript" => transcript = true,
            "--sheet" => sheet = true,
            "--play" => play = true,
            "--force-load" => force_load = true,
            "--save" => { save_to = args.get(i + 1).cloned(); i += 1; }
            "--load" => { load_from = args.get(i + 1).cloned(); i += 1; }
            other => { eprintln!("unknown option {}", other); return 2; }
        }
        i += 1;
    }
    let (mut cfg, items) = match load_project(project) {
        Ok(x) => x,
        Err(e) => { eprintln!("error: {}", e); return 2; }
    };
    let mut replay: Vec<usize> = vec![];
    let mut replay_answers: Vec<String> = vec![];
    let mut replay_picks: Vec<String> = vec![];
    let mut migrate = false;
    if let Some(path) = &load_from {
        let slot = if !std::path::Path::new(path).exists() { ley_core::save::slot_path(project, path).ok() } else { None };
        let path = slot.as_ref().unwrap_or(path);
        let data = match ley_core::save::read_save(path) {
            Ok(d) => d,
            Err(e) => { eprintln!("error: {}", e); return 2; }
        };
        if data.program != ley_core::save::program_fingerprint(project) && !force_load {
            if data.picks.is_empty() && !data.choices.is_empty() {
                eprintln!("error: the game has changed since this save was made, so replaying it could go somewhere else. Use --force-load to try anyway.");
                return 2;
            }
            migrate = true;
        }
        seed = Some(data.seed);
        replay_picks = data.picks;
        replay = data.choices;
        replay_answers = data.answers;
        play = true;
    }
    if let Some(s) = seed {
        cfg.seed = s;
    }
    let seed_used = cfg.seed;
    let ach_file = if play && load_from.is_none() && save_to.is_none() && std::path::Path::new(project).is_dir() { Some(format!("{}/.ley-achievements", project.trim_end_matches('/'))) } else { None };
    let mut kept: Vec<String> = vec![];
    if let Some(f) = &ach_file {
        if let Ok(t) = std::fs::read_to_string(f) {
            kept = t.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
        }
    }
    let mut first = Some((cfg, items));
    let mut replay_answers = replay_answers;
    let (mut g, r) = loop {
        let (cfg, items) = match first.take() {
            Some(x) => x,
            None => match load_project(project) {
                Ok((mut c, i)) => { if let Some(s) = seed { c.seed = s; } (c, i) }
                Err(e) => { eprintln!("error: {}", e); return 2; }
            },
        };
        let mut g = match Game::new(cfg, items) {
            Ok(g) => g,
            Err(e) => { eprintln!("error: {}", e); return 2; }
        };
        if play {
            g.chooser = Chooser::Interactive { project: project.clone(), seed: seed_used, replay: replay.clone(), picks: replay_picks.clone(), migrate, idx: 0, recap: false };
        } else if let Some(c) = &choices {
            g.chooser = Chooser::Scripted(c.split(',').filter_map(|x| x.trim().parse().ok()).collect(), 0);
        }
        replay_answers.extend(answers.iter().cloned());
        g.answer_queue = replay_answers.clone();
        g.unlocked = kept.clone();
        g.live_ask = play;
        g.echo = !transcript && replay.is_empty();
        let r = g.run();
        if let Some(path) = &save_to {
            match ley_core::save::write_save(path, project, seed_used, &g.choice_log, &g.answers_log, &g.pick_log, &g.checkpoints, g.tick_no, g.scene_count, &g.ending) {
                Ok(()) => println!("[save written to {}]", path),
                Err(e) => eprintln!("error: {}", e),
            }
        }
        if let Some(f) = &ach_file {
            if !g.unlocked.is_empty() {
                let _ = std::fs::write(f, g.unlocked.join("\n") + "\n");
            }
        }
        if let Some(rl) = g.reload.take() {
            println!("\n[going back: replaying {} choices]\n", rl.choices.len());
            replay = rl.choices;
            replay_picks = rl.picks;
            migrate = rl.migrate;
            replay_answers = rl.answers;
            kept = g.unlocked.clone();
            continue;
        }
        if !play || load_from.is_some() || transcript || r.is_err() {
            break (g, r);
        }
        if g.restart && g.choice_log.is_empty() && g.answers_log.is_empty() {
            println!("\n[the game restarted before the player chose anything, so it stops here]");
            break (g, r);
        }
        if g.restart {
            println!("\n[restarting]\n");
        } else {
            use std::io::{BufRead, Write};
            print!("\nPlay again? (y/n) ");
            let _ = std::io::stdout().flush();
            let mut line = String::new();
            let n = std::io::stdin().lock().read_line(&mut line).unwrap_or(0);
            if n == 0 || !matches!(line.trim().to_lowercase().as_str(), "y" | "yes") {
                break (g, r);
            }
        }
        kept = g.unlocked.clone();
        replay_answers = vec![];
    };
    if !replay.is_empty() && !g.echo && r.is_ok() && !transcript {
        // the game ended while the save was still replaying: show where it ended
        let start = g.out.iter().rposition(|l| l.starts_with("--- ")).unwrap_or(0);
        println!("[resumed at {} {}, after {} choices]", g.cfg.tick_name, g.tick_no, replay.len());
        for l in &g.out[start..] {
            println!("{}", l);
        }
    }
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
    if sheet {
        match g.instances.get("player") {
            Some(ley_core::value::Value::Obj(p)) => {
                let p = p.clone();
                let t = match g.stats_text(&p) { Ok(t) => t, Err(_) => g.sheet_text(&p) };
                println!("\n{}", t);
            }
            _ => println!("\n(this game has no player character; add `player Hero` to give it one)"),
        }
    }
    0
}

/// `ley test PROJECT [--runs N]`: many playthroughs with a random player; the same report as the Python tool.
fn cmd_test(args: &[String]) -> i32 {
    let project = &args[1];
    let mut runs: i64 = 200;
    let (mut goal, mut seeds, mut limit): (Option<String>, i64, i64) = (None, 5, 3000);
    let mut every = false;
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--runs" => { runs = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(200); i += 1; }
            "--every-option" => { every = true; }
            "--goal" => { goal = args.get(i + 1).cloned(); i += 1; }
            "--seeds" => { seeds = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(5); i += 1; }
            "--limit" => { limit = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(3000); i += 1; }
            other => { eprintln!("unknown option {}", other); return 2; }
        }
        i += 1;
    }
    if every {
        return cmd_every_option(project, seeds, limit);
    }
    if let Some(goal) = goal {
        return cmd_goal(project, &goal, seeds, limit);
    }
    let (cfg0, items) = match load_project(project) {
        Ok(x) => x,
        Err(e) => { eprintln!("error: {}", e); return 2; }
    };
    let all_scenes: Vec<String> = items.iter().filter_map(|it| if let ley_core::ast::Item::Scene(s) = it { Some(s.name.clone()) } else { None }).collect();
    let mut endings: Vec<(String, i64)> = Vec::new();
    let mut reach: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    let mut warn: Vec<((String, String), i64)> = Vec::new();
    let mut ticks: Vec<i64> = Vec::new();
    let mut errors: Vec<(i64, String)> = Vec::new();
    let mut got: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    let bump = |v: &mut Vec<(String, i64)>, k: String| {
        if let Some(e) = v.iter_mut().find(|e| e.0 == k) { e.1 += 1 } else { v.push((k, 1)) }
    };
    for n in 0..runs {
        let seed = cfg0.seed * 1000 + n;
        let (mut cfg, items) = match load_project(project) {
            Ok(x) => x,
            Err(e) => { eprintln!("error: {}", e); return 2; }
        };
        cfg.seed = seed;
        let mut g = match Game::new(cfg, items) {
            Ok(g) => g,
            Err(e) => { eprintln!("error: {}", e); return 2; }
        };
        g.echo = false;
        match g.run() {
            Ok(_) => {
                bump(&mut endings, g.ending.clone().or(g.stop.clone()).unwrap_or("None".into()));
                for (s, _) in &g.visits { *reach.entry(s.clone()).or_insert(0) += 1; }
                ticks.push(g.tick_no);
                for n in &g.unlocked { *got.entry(n.clone()).or_insert(0) += 1; }
                for (k, c) in &g.warnings {
                    let _ = c;
                    if let Some(e) = warn.iter_mut().find(|e| e.0 == *k) { e.1 += 1 } else { warn.push((k.clone(), 1)) }
                }
            }
            Err(e) => {
                bump(&mut endings, "error".into());
                ticks.push(0);
                errors.push((seed, e.to_string()));
            }
        }
    }
    let mut ends = endings.clone();
    ends.sort_by(|a, b| b.1.cmp(&a.1));
    println!("{} playthroughs (random player)\n\nEndings:", runs);
    for (k, v) in &ends { println!("  {:5}  {}", v, k); }
    println!("\nScenes reached (playthroughs that saw them):");
    for s in &all_scenes { println!("  {:5}  {}", reach.get(s).copied().unwrap_or(0), s); }
    let never: Vec<&String> = all_scenes.iter().filter(|s| reach.get(*s).copied().unwrap_or(0) == 0).collect();
    if !never.is_empty() {
        println!("\nNever reached: {}", never.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "));
    }
    if !cfg0.achievements.is_empty() {
        println!("\nAchievements (playthroughs that unlocked them):");
        for (n, _) in &cfg0.achievements { println!("  {:5}  {}", got.get(n).copied().unwrap_or(0), n); }
        let missed: Vec<&str> = cfg0.achievements.iter().filter(|(n, _)| got.get(n).copied().unwrap_or(0) == 0).map(|(n, _)| n.as_str()).collect();
        if !missed.is_empty() {
            println!("\nNever unlocked: {}", missed.join(", "));
        }
    }
    ticks.sort();
    if !ticks.is_empty() {
        println!("\nLength in ticks: min {}, median {}, max {}", ticks[0], ticks[ticks.len() / 2], ticks[ticks.len() - 1]);
    }
    if !warn.is_empty() {
        warn.sort_by(|a, b| b.1.cmp(&a.1));
        println!("\nWarnings:");
        for ((c, m), n) in &warn { println!("  {}: {} (in {} runs)", c, m, n); }
    }
    if let Some((seed, e)) = errors.first() {
        println!("\n{} runs hit an error. First: {} (seed {})", errors.len(), e, seed);
        return 1;
    }
    0
}

fn rel(p: &std::path::Path) -> String {
    let abs = if p.is_absolute() { p.to_path_buf() } else { p.to_path_buf() };
    let base = std::env::current_dir().unwrap_or_default();
    let p2 = abs.strip_prefix(&base).unwrap_or(&abs);
    p2.components().filter(|c| !matches!(c, std::path::Component::CurDir)).collect::<std::path::PathBuf>().to_string_lossy().to_string()
}

/// `ley format PROJECT [--check]`
fn cmd_format(args: &[String]) -> i32 {
    let check = args.iter().skip(2).any(|a| a == "--check");
    let mut changed = 0;
    for fp in ley_core::formatter::project_files(&args[1]) {
        let src = match std::fs::read_to_string(&fp) {
            Ok(s) => s.replace("\r\n", "\n").replace('\r', "\n"), // like Python's text mode
            Err(e) => { eprintln!("error: cannot read {}: {}", fp.display(), e); return 2; }
        };
        let new = match ley_core::formatter::format_text(&src) {
            Ok(n) => n,
            Err(e) => { eprintln!("error: {}", e); return 2; }
        };
        if new != src {
            changed += 1;
            if check {
                println!("would change {}", rel(&fp));
            } else {
                if let Err(e) = std::fs::write(&fp, &new) {
                    eprintln!("error: cannot write {}: {}", fp.display(), e);
                    return 2;
                }
                println!("formatted {}", rel(&fp));
            }
        }
    }
    if changed == 0 {
        println!("already formatted");
    }
    if check && changed > 0 { 1 } else { 0 }
}

/// `ley graph PROJECT [--out FILE]`: the branch map as JSON (nodes, edges, warnings).
fn cmd_graph(args: &[String]) -> i32 {
    let mut out_file: Option<String> = None;
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => { out_file = args.get(i + 1).cloned(); i += 1; }
            other => { eprintln!("unknown option {}", other); return 2; }
        }
        i += 1;
    }
    let (cfg, items) = match load_project(&args[1]) {
        Ok(x) => x,
        Err(e) => { eprintln!("error: {}", e); return 2; }
    };
    let mut g = match Game::new(cfg, items) {
        Ok(g) => g,
        Err(e) => { eprintln!("error: {}", e); return 2; }
    };
    let graph = ley_core::analysis::build_graph(&mut g);
    let mut text = String::new();
    ley_core::analysis::dumps(&graph.to_json(), 0, &mut text);
    if let Some(f) = out_file {
        if let Err(e) = std::fs::write(&f, &text) {
            eprintln!("error: cannot write {}: {}", f, e);
            return 2;
        }
        println!("wrote {}: {} nodes, {} edges, {} warnings", f, graph.nodes.len(), graph.edges.len(), graph.warnings.len());
    } else {
        println!("{}", text);
    }
    for w in &graph.warnings {
        eprintln!("{} line {}: {}", w.code, w.line, w.message);
    }
    0
}

/// `ley fix PROJECT [--check]`: applies the linter's suggestions that can be done mechanically.
fn cmd_fix(args: &[String]) -> i32 {
    use ley_core::formatter::{fix_text, LintLine};
    let check = args.iter().skip(2).any(|a| a == "--check");
    let mut total = 0usize;
    for _round in 0..5 {
        let (cfg, items) = match load_project(&args[1]) {
            Ok(x) => x,
            Err(e) => { eprintln!("error: {}", e); return 2; }
        };
        let mut g = match Game::new(cfg, items) {
            Ok(g) => g,
            Err(e) => { eprintln!("error: {}", e); return 2; }
        };
        let warns = ley_core::analysis::build_graph(&mut g).warnings;
        let mut by_file: Vec<(String, Vec<LintLine>)> = Vec::new();
        for w in &warns {
            let Some(sc) = w.scene.as_ref().and_then(|n| g.scenes.get(n)) else { continue };
            if !matches!(w.code.as_str(), "S001" | "S003" | "S004") {
                continue;
            }
            let ll = LintLine { code: w.code.clone(), line: w.line };
            if let Some(e) = by_file.iter_mut().find(|e| e.0 == sc.file) {
                e.1.push(ll);
            } else {
                by_file.push((sc.file.clone(), vec![ll]));
            }
        }
        let mut did = 0usize;
        for (fp, ws) in &by_file {
            let src = match std::fs::read_to_string(fp) {
                Ok(s) => s.replace("\r\n", "\n").replace('\r', "\n"),
                Err(e) => { eprintln!("error: cannot read {}: {}", fp, e); return 2; }
            };
            let (new, mut fixed) = fix_text(&src, ws);
            if fixed.is_empty() {
                continue;
            }
            if let Err(e) = ley_core::parse_file(&new, fp) {
                eprintln!("error: {}", e); // the fixed file must still parse, or nothing is written
                return 2;
            }
            fixed.sort();
            let shown = rel(std::path::Path::new(fp));
            if check {
                for (code, line) in &fixed { println!("{} line {}: {} can be fixed", shown, line, code); }
            } else {
                if let Err(e) = std::fs::write(fp, &new) {
                    eprintln!("error: cannot write {}: {}", fp, e);
                    return 2;
                }
                for (code, line) in &fixed { println!("fixed {} in {} line {}", code, shown, line); }
            }
            did += fixed.len();
        }
        total += did;
        if did == 0 || check {
            break;
        }
    }
    let (cfg, items) = match load_project(&args[1]) {
        Ok(x) => x,
        Err(e) => { eprintln!("error: {}", e); return 2; }
    };
    let mut g = match Game::new(cfg, items) {
        Ok(g) => g,
        Err(e) => { eprintln!("error: {}", e); return 2; }
    };
    let left: Vec<_> = ley_core::analysis::build_graph(&mut g).warnings.into_iter().filter(|w| w.code.starts_with('S')).collect();
    let head = if !check { format!("{} fixed", total) } else { format!("{} can be fixed", total) };
    let tail = if left.is_empty() { String::new() } else { format!("; {} suggestions need a person", left.len()) };
    println!("{} {}", head, tail);
    for w in &left {
        println!("  {} line {}: {}", w.code, w.line, w.message);
    }
    if check && total > 0 { 1 } else { 0 }
}

/// `ley test PROJECT --goal ending:Thaw|scene:NAME|tag:NAME`: search the player's choices for a way to reach a goal.
fn count_words(parts: &[ley_core::ast::Part]) -> usize {
    use ley_core::ast::Part;
    let mut s = String::new();
    let mut extra = 0;
    for p in parts {
        match p {
            Part::Lit(t) => s.push_str(t),
            Part::Interp(_) => s.push('#'),
            Part::Cond { branches, otherwise } => {
                extra += branches.iter().map(|(_, b)| count_words(b)).sum::<usize>() + otherwise.as_ref().map_or(0, |o| count_words(o));
            }
            Part::Variants { alts, .. } => extra += alts.iter().map(|a| count_words(a)).sum::<usize>(),
        }
    }
    s.split_whitespace().count() + extra
}

fn scene_words(body: &[ley_core::ast::Stmt]) -> usize {
    use ley_core::ast::Stmt;
    let mut all = Vec::new();
    ley_core::analysis::walk(body, true, &mut all);
    let mut n = 0;
    for (s, _) in all {
        match s {
            Stmt::Narrate(t) => n += count_words(&t.parts),
            Stmt::Finish(Some(t)) => n += count_words(&t.parts),
            Stmt::Hub { options, .. } => {
                for o in options {
                    n += count_words(&o.text.parts) + o.hint.as_ref().map_or(0, |h| count_words(&h.parts));
                }
            }
            _ => {}
        }
    }
    n
}

fn cmd_words(project: &str) -> i32 {
    let (_, items) = match load_project(project) {
        Ok(x) => x,
        Err(e) => { eprintln!("error: {}", e); return 2; }
    };
    let rows: Vec<(String, usize)> = items.iter().filter_map(|it| if let ley_core::ast::Item::Scene(s) = it { Some((s.name.clone(), scene_words(&s.body))) } else { None }).collect();
    println!("{} words the player can read, in {} scenes.\n", rows.iter().map(|r| r.1).sum::<usize>(), rows.len());
    for (name, n) in &rows { println!("  {:6}  {}", n, name); }
    0
}

fn cmd_every_option(project: &str, seeds: i64, limit: i64) -> i32 {
    use std::collections::{HashSet, VecDeque};
    let (cfg0, items) = match load_project(project) {
        Ok(x) => x,
        Err(e) => { eprintln!("error: {}", e); return 2; }
    };
    drop(items);
    let mut log = ley_core::interp::HubLog::default();
    let (mut total, mut complete, mut errors) = (0i64, 0i64, 0i64);
    let mut first_err: Option<(String, i64, String)> = None;
    for k in 0..seeds {
        let seed = cfg0.seed * 1000 + k;
        let mut queue: VecDeque<Vec<usize>> = VecDeque::from(vec![vec![]]);
        let mut seen: HashSet<Vec<usize>> = HashSet::new();
        seen.insert(vec![]);
        let mut exhausted = true;
        while let Some(prefix) = queue.pop_front() {
            if total >= limit {
                exhausted = false;
                break;
            }
            total += 1;
            let (mut cfg, items) = match load_project(project) {
                Ok(x) => x,
                Err(e) => { eprintln!("error: {}", e); return 2; }
            };
            cfg.seed = seed;
            let mut g = match Game::new(cfg, items) {
                Ok(g) => g,
                Err(e) => { eprintln!("error: {}", e); return 2; }
            };
            g.echo = false;
            g.hub_log = Some(ley_core::interp::HubLog::default());
            g.chooser = Chooser::Search { prefix: prefix.clone(), sizes: vec![], taken: vec![] };
            let res = g.run();
            if let Some(l) = g.hub_log.take() {
                log.declared.extend(l.declared);
                log.offered.extend(l.offered);
                log.chosen.extend(l.chosen);
            }
            let (sizes, taken) = match std::mem::replace(&mut g.chooser, Chooser::Random) {
                Chooser::Search { sizes, taken, .. } => (sizes, taken),
                _ => (vec![], vec![]),
            };
            if let Err(e) = res {
                errors += 1;
                if first_err.is_none() {
                    first_err = Some((e.to_string(), seed, taken.iter().map(|c| (c + 1).to_string()).collect::<Vec<_>>().join(",")));
                }
                continue;
            }
            for i in prefix.len()..taken.len() {
                for alt in 0..sizes[i] {
                    if alt != taken[i] {
                        let mut nxt: Vec<usize> = taken[..i].to_vec();
                        nxt.push(alt);
                        if seen.insert(nxt.clone()) {
                            queue.push_back(nxt);
                        }
                    }
                }
            }
        }
        if exhausted {
            complete += 1;
        } else {
            break;
        }
    }
    let tried = seeds.min(complete + if complete == seeds { 0 } else { 1 });
    println!("Every-option check: {} playthroughs over {} seed(s).", total, tried);
    if complete == tried {
        println!("  Every choice path was tried.");
    } else {
        println!("  Stopped at the limit of {}; raise it with --limit.", limit);
    }
    let never: Vec<&(usize, String)> = log.declared.difference(&log.offered).collect();
    let unchosen: Vec<&(usize, String)> = log.offered.difference(&log.chosen).collect();
    if !never.is_empty() {
        println!("\nOptions that were never available (their `if` or `needs` was never true when the hub came up):");
        for (ln, label) in &never { println!("  line {}: \"{}\"", ln, label); }
    }
    if !unchosen.is_empty() {
        println!("\nOptions that were available but never chosen (the search stopped early):");
        for (ln, label) in &unchosen { println!("  line {}: \"{}\"", ln, label); }
    }
    if never.is_empty() && unchosen.is_empty() {
        println!("\nEvery option of the {} option(s) in the hubs that came up was available and chosen at least once.", log.declared.len());
    }
    if let Some((msg, seed, ch)) = first_err {
        println!("\n{} playthroughs hit an error. First: {}", errors, msg);
        println!("  replay: ley run {} --seed {}{}", project, seed, if ch.is_empty() { String::new() } else { format!(" --choices {}", ch) });
        return 1;
    }
    0
}

fn cmd_goal(project: &str, goal: &str, seeds: i64, limit: i64) -> i32 {
    use std::collections::{HashSet, VecDeque};
    let Some((kind, name)) = goal.split_once(':') else {
        println!("a goal looks like ending:Thaw, scene:dragon_fight or tag:romance");
        return 2;
    };
    if !matches!(kind, "ending" | "scene" | "tag") {
        println!("unknown goal kind `{}`; use ending, scene or tag", kind);
        return 2;
    }
    let (cfg0, items) = match load_project(project) {
        Ok(x) => x,
        Err(e) => { eprintln!("error: {}", e); return 2; }
    };
    let scenes: Vec<&std::rc::Rc<ley_core::ast::SceneDecl>> = items.iter().filter_map(|it| if let ley_core::ast::Item::Scene(s) = it { Some(s) } else { None }).collect();
    if kind == "scene" && !scenes.iter().any(|s| s.name == name) {
        println!("no scene called `{}`", name);
        return 2;
    }
    if kind == "tag" && !scenes.iter().any(|s| s.tags.iter().any(|t| t == name)) {
        println!("no scene has the tag \"{}\"", name);
        return 2;
    }
    drop(scenes);
    drop(items);
    let (mut total, mut complete, mut errors) = (0i64, 0i64, 0i64);
    for k in 0..seeds {
        let seed = cfg0.seed * 1000 + k;
        let mut queue: VecDeque<Vec<usize>> = VecDeque::from(vec![vec![]]);
        let mut seen: HashSet<Vec<usize>> = HashSet::new();
        seen.insert(vec![]);
        let mut exhausted = true;
        while let Some(prefix) = queue.pop_front() {
            if total >= limit {
                exhausted = false;
                break;
            }
            total += 1;
            let (mut cfg, items) = match load_project(project) {
                Ok(x) => x,
                Err(e) => { eprintln!("error: {}", e); return 2; }
            };
            cfg.seed = seed;
            let mut g = match Game::new(cfg, items) {
                Ok(g) => g,
                Err(_) => { errors += 1; continue; }
            };
            g.echo = false;
            g.chooser = Chooser::Search { prefix: prefix.clone(), sizes: vec![], taken: vec![] };
            if g.run().is_err() {
                errors += 1;
                continue;
            }
            let (sizes, taken) = match std::mem::replace(&mut g.chooser, Chooser::Random) {
                Chooser::Search { sizes, taken, .. } => (sizes, taken),
                _ => (vec![], vec![]),
            };
            let reached = match kind {
                "ending" => g.ending.as_deref() == Some(name),
                "scene" => g.visits.get(name).copied().unwrap_or(0) > 0,
                _ => g.scenes.iter().any(|(sn, sc)| g.visits.get(sn).copied().unwrap_or(0) > 0 && sc.tags.iter().any(|t| t == name)),
            };
            if reached {
                let ch = taken.iter().map(|c| (c + 1).to_string()).collect::<Vec<_>>().join(",");
                println!("FOUND after {} playthroughs.", total);
                println!("  seed {}, choices {}", seed, if ch.is_empty() { "(none needed)" } else { &ch });
                println!("  ending: {}   ticks: {}", g.ending.clone().unwrap_or("None".into()), g.tick_no);
                println!("  replay: ley run {} --seed {}{}", project, seed, if ch.is_empty() { String::new() } else { format!(" --choices {}", ch) });
                return 0;
            }
            for i in prefix.len()..taken.len() {
                for alt in 0..sizes[i] {
                    if alt != taken[i] {
                        let mut nxt: Vec<usize> = taken[..i].to_vec();
                        nxt.push(alt);
                        if seen.insert(nxt.clone()) {
                            queue.push_back(nxt);
                        }
                    }
                }
            }
        }
        if exhausted {
            complete += 1;
        } else {
            break;
        }
    }
    let tried = seeds.min(complete + if complete == seeds { 0 } else { 1 });
    println!("NOT FOUND in {} playthroughs over {} seed(s).", total, tried);
    if complete > 0 {
        println!("  Every choice path was tried for {} seed(s); the goal is not reachable with those seeds.", complete);
        println!("  (Random events can differ with other seeds, so this is not a proof for every seed.)");
    } else {
        println!("  The search stopped at the limit of {}; raise it with --limit.", limit);
    }
    if errors > 0 {
        println!("  {} playthroughs ended in an error and were skipped (run `ley test PROJECT` to see them).", errors);
    }
    1
}
