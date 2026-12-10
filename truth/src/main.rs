//! Dumps Lean's syntax trees (CMD lines of lean/dump_tree.lean) for the files in a list file
//! and records evidence (per-file wall time of the lean process, size of the Mathlib directory).
//!
//! usage: truth_dump <package> <package-root> <out-dir> <list-file> <dump_tree.lean> [shard shards] [--evidence OUT.json]
//! env: LEAN_MATHLIB (required), LEAN_BIN (default: lean)
//! exit: 0 = all files dumped, 1 = some file failed / missing .olean, 2 = bad input

use serde_json::json;
use std::io::Write;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

fn die(msg: String) -> ! {
    eprintln!("error: {}", msg);
    std::process::exit(2);
}

fn has_olean(dir: &Path) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else { return false };
    for e in rd.flatten() {
        let Ok(t) = e.file_type() else { continue };
        if t.is_dir() {
            if has_olean(&e.path()) {
                return true;
            }
        } else if e.path().extension().map_or(false, |x| x == "olean") {
            return true;
        }
    }
    false
}

/// Sum of the sizes of all regular files below `dir` (symlinks are not followed).
fn dir_bytes(dir: &Path) -> u64 {
    let rd = std::fs::read_dir(dir).unwrap_or_else(|e| die(format!("{}: {}", dir.display(), e)));
    let mut total = 0;
    for e in rd {
        let e = e.unwrap_or_else(|e| die(format!("{}: {}", dir.display(), e)));
        let t = e.file_type().unwrap_or_else(|e| die(format!("{}: {}", e, dir.display())));
        if t.is_dir() {
            total += dir_bytes(&e.path());
        } else if t.is_file() {
            total += e.metadata().unwrap_or_else(|er| die(format!("{}: {}", e.path().display(), er))).len();
        }
    }
    total
}

fn main() {
    let mut pos: Vec<String> = Vec::new();
    let mut evidence: Option<String> = None;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        if a == "--evidence" {
            evidence = it.next();
        } else {
            pos.push(a);
        }
    }
    if pos.len() != 5 && pos.len() != 7 {
        die("usage: truth_dump <package> <package-root> <out-dir> <list-file> <dump_tree.lean> [shard shards] [--evidence OUT.json]".into());
    }
    let num = |i: usize, d: usize| pos.get(i).map_or(d, |s| s.parse().unwrap_or_else(|_| die(format!("not a number: {}", s))));
    let (idx, cnt) = (num(5, 0), num(6, 1));
    if cnt < 1 || idx >= cnt {
        die("invalid shard/shards".into());
    }
    let (pkg, root, out, list, dump) = (&pos[0], Path::new(&pos[1]), Path::new(&pos[2]), &pos[3], &pos[4]);
    let mathlib = std::env::var("LEAN_MATHLIB").unwrap_or_else(|_| die("LEAN_MATHLIB is not set".into()));
    let lean_bin = std::env::var("LEAN_BIN").unwrap_or_else(|_| "lean".into());

    let mut lp = format!("{}/.lake/build/lib/lean", mathlib);
    let mut pkgs: Vec<_> = std::fs::read_dir(Path::new(&mathlib).join(".lake/packages"))
        .unwrap_or_else(|e| die(format!("{}/.lake/packages: {}", mathlib, e)))
        .flatten()
        .map(|e| e.path())
        .collect();
    pkgs.sort();
    for d in pkgs {
        let lib = d.join(".lake/build/lib/lean");
        if has_olean(&lib) {
            lp.push(':');
            lp.push_str(&lib.to_string_lossy());
        } else {
            eprintln!(
                "ERROR: no .olean for {}; imports would fail and produce broken trees",
                d.file_name().unwrap().to_string_lossy()
            );
            std::process::exit(1);
        }
    }
    let mathlib_bytes = dir_bytes(Path::new(&mathlib));

    let list_text = std::fs::read_to_string(list).unwrap_or_else(|e| die(format!("{}: {}", list, e)));
    std::fs::create_dir_all(out.join(pkg)).unwrap_or_else(|e| die(format!("{}: {}", out.display(), e)));
    let failures_path = out.join(format!("{}.failures.txt", pkg));

    let (mut ok, mut fail, mut total_ns) = (0usize, 0usize, 0u64);
    let mut files = Vec::new();
    for (i, rel) in list_text.lines().enumerate() {
        if i % cnt != idx {
            continue;
        }
        let dst = out.join(pkg).join(format!("{}.txt", rel));
        std::fs::create_dir_all(dst.parent().unwrap()).unwrap_or_else(|e| die(format!("{}: {}", dst.display(), e)));
        let t0 = Instant::now();
        let o = Command::new(&lean_bin)
            .arg("--run")
            .arg(dump)
            .arg(root.join(rel))
            .env("LEAN_PATH", &lp)
            .output()
            .unwrap_or_else(|e| die(format!("{}: {}", lean_bin, e)));
        let ns = t0.elapsed().as_nanos() as u64;
        let mut cmds: Vec<u8> = Vec::new();
        for line in o.stdout.split(|&b| b == b'\n') {
            if line.starts_with(b"CMD ") {
                cmds.extend_from_slice(line);
                cmds.push(b'\n');
            }
        }
        total_ns += ns;
        if !cmds.is_empty() {
            let tmp = dst.with_extension("txt.tmp");
            std::fs::write(&tmp, &cmds).unwrap_or_else(|e| die(format!("{}: {}", tmp.display(), e)));
            std::fs::rename(&tmp, &dst).unwrap_or_else(|e| die(format!("{}: {}", dst.display(), e)));
            println!("OK   {}", rel);
            ok += 1;
            files.push(json!({"file": rel, "status": "ok", "parse_ns": ns, "info": ""}));
        } else {
            let code = o.status.code().map_or("signal".to_string(), |c| c.to_string());
            println!("FAIL {} (lean exit={})", rel, code);
            let head = &o.stderr[..o.stderr.len().min(1500)];
            for l in String::from_utf8_lossy(head).lines() {
                println!("    | {}", l);
            }
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&failures_path)
                .unwrap_or_else(|e| die(format!("{}: {}", failures_path.display(), e)));
            writeln!(f, "{}", rel).unwrap();
            fail += 1;
            files.push(json!({"file": rel, "status": "fail", "parse_ns": ns, "info": format!("lean exit={}", code)}));
        }
    }
    println!("{} shard {}/{}: failures={}", pkg, idx, cnt, fail);
    println!("total parse time: {:.3} s", total_ns as f64 / 1e9);

    if let Some(ev) = evidence {
        let j = json!({
            "package": pkg, "shard": idx, "shards": cnt,
            "result": if fail == 0 { "PASS" } else { "FAIL" },
            "counts": {"total": ok + fail, "ok": ok, "fail": fail},
            "mathlib_dir": {"bytes": mathlib_bytes},
            "total_parse_ns": total_ns,
            "files": files,
        });
        std::fs::write(&ev, serde_json::to_string_pretty(&j).unwrap() + "\n").unwrap_or_else(|e| die(format!("{}: {}", ev, e)));
    }
    std::process::exit(if fail == 0 { 0 } else { 1 });
}
