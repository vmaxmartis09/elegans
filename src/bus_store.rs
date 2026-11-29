use chrono::Utc;
use serde_json::{json, Value};
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn regular_file(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => Ok(true),
        Ok(_) => Err(io::Error::new(
            ErrorKind::InvalidData,
            "expected a regular bus file",
        )),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

fn lock(path: &Path) -> io::Result<File> {
    regular_file(path)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.lock()?;
    Ok(file)
}

fn read_task(path: &Path) -> io::Result<Option<Value>> {
    if !regular_file(path)? {
        return Ok(None);
    }
    let doc: Value = serde_json::from_reader(File::open(path)?)?;
    if !doc.is_object() {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "expected a JSON object",
        ));
    }
    Ok(Some(doc))
}

fn bus_error(error: impl std::fmt::Display) -> i32 {
    eprintln!("@fe:bus_err{}", json!({"msg": error.to_string()}));
    1
}

pub(crate) fn valid_task_id(task_id: &str) -> bool {
    !task_id.is_empty()
        && task_id.len() <= 96
        && task_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub(crate) fn write_atomic(target: &Path, content: &[u8]) -> std::io::Result<()> {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let file_name = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("bus.json");
    let tmp = parent.join(format!(".{file_name}.tmp.{}.{seq}", std::process::id()));
    let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let result = f.write_all(content).and_then(|_| f.sync_all());
    drop(f);
    let result = result.and_then(|_| fs::rename(&tmp, target));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

pub fn run_bus(args: &[String]) -> i32 {
    let root = crate::router::detect_workspace_root();
    let bus_dir = root.join("ai/state/bus");
    if let Err(e) = fs::create_dir_all(&bus_dir) {
        eprintln!("@fe:bus_err{{\"msg\":\"cannot create bus dir: {e}\"}}");
        return 1;
    }
    match (root.canonicalize(), bus_dir.canonicalize()) {
        (Ok(root), Ok(bus)) if bus == root.join("ai/state/bus") => {}
        _ => return bus_error("bus directory must resolve inside the workspace"),
    }
    let mem_file = root.join("ai/state/memory.jsonl");

    let sub = args.first().map(|s| s.as_str()).unwrap_or("list");
    match sub {
        "put" => {
            if args.len() < 4 {
                eprintln!("Usage: fe-core bus put <task_id> <key> <json_or_val>");
                return 1;
            }
            let task_id = &args[1];
            if !valid_task_id(task_id) {
                eprintln!("@fe:bus_err{{\"msg\":\"invalid task_id '{task_id}'\"}}");
                return 1;
            }
            let key = &args[2];
            let val_raw = &args[3];
            let lock_path = bus_dir.join(format!("{task_id}.lock"));
            let _guard = match lock(&lock_path) {
                Ok(g) => g,
                Err(e) => {
                    eprintln!("@fe:bus_err{{\"msg\":\"{e}\"}}");
                    return 1;
                }
            };
            let file = bus_dir.join(format!("{task_id}.json"));
            let mut doc = match read_task(&file) {
                Ok(doc) => doc.unwrap_or_else(|| json!({})),
                Err(e) => return bus_error(e),
            };
            let parsed_val: Value =
                serde_json::from_str(val_raw).unwrap_or_else(|_| Value::String(val_raw.clone()));
            if key == "updated_at" {
                return bus_error("updated_at is reserved for bus metadata");
            }
            doc[key] = parsed_val;
            doc["updated_at"] = Value::String(Utc::now().to_rfc3339());
            let body = serde_json::to_string_pretty(&doc).unwrap_or_default();
            if let Err(e) = write_atomic(&file, body.as_bytes()) {
                eprintln!("@fe:bus_err{{\"msg\":\"write failed: {e}\"}}");
                return 1;
            }
            println!(
                "@fe:bus{}",
                json!({"op":"put","task":task_id,"key":key,"ref":format!("bus://{task_id}/{key}")})
            );
            0
        }
        "get" => {
            if args.len() < 3 {
                eprintln!("Usage: fe-core bus get <task_id> <key>");
                return 1;
            }
            let task_id = &args[1];
            if !valid_task_id(task_id) {
                eprintln!("@fe:bus_err{{\"msg\":\"invalid task_id '{task_id}'\"}}");
                return 1;
            }
            let key = &args[2];
            let file = bus_dir.join(format!("{task_id}.json"));
            match read_task(&file) {
                Ok(doc) => println!(
                    "{}",
                    doc.as_ref()
                        .and_then(|doc| doc.get(key))
                        .unwrap_or(&Value::Null)
                ),
                Err(e) => return bus_error(e),
            }
            0
        }
        "dump" => {
            if args.len() < 2 {
                eprintln!("Usage: fe-core bus dump <task_id>");
                return 1;
            }
            let task_id = &args[1];
            if !valid_task_id(task_id) {
                eprintln!("@fe:bus_err{{\"msg\":\"invalid task_id '{task_id}'\"}}");
                return 1;
            }
            let file = bus_dir.join(format!("{task_id}.json"));
            match read_task(&file) {
                Ok(doc) => println!("{}", doc.unwrap_or_else(|| json!({}))),
                Err(e) => return bus_error(e),
            }
            0
        }
        "remember" => {
            let note = args.get(1).cloned().unwrap_or_default();
            let tag = args
                .get(2)
                .cloned()
                .unwrap_or_else(|| "general".to_string());
            let entry = json!({
                "at": Utc::now().to_rfc3339(),
                "tag": tag,
                "lesson": note
            });
            let mut line = serde_json::to_string(&entry).unwrap_or_default();
            line.push('\n');
            let lock_path = root.join("ai/state/memory.lock");
            let _guard = match lock(&lock_path) {
                Ok(file) => file,
                Err(e) => return bus_error(e),
            };
            let result = regular_file(&mem_file).and_then(|_| {
                OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&mem_file)?
                    .write_all(line.as_bytes())
            });
            if let Err(e) = result {
                return bus_error(e);
            }
            println!("@fe:mem{}", json!({"op":"saved","tag":tag}));
            0
        }
        "recall" => {
            let kw = args.get(1).map(|s| s.to_lowercase()).unwrap_or_default();
            let mut hits = Vec::new();
            if let Ok(raw) = fs::read_to_string(&mem_file) {
                for l in raw.lines().rev() {
                    if kw.is_empty() || l.to_lowercase().contains(&kw) {
                        if let Ok(v) = serde_json::from_str::<Value>(l) {
                            hits.push(v);
                        }
                    }
                    if hits.len() >= 5 {
                        break;
                    }
                }
            }
            println!("@fe:mem{}", json!({ "query": kw, "hits": hits }));
            0
        }
        _ => {
            let mut tasks = Vec::new();
            if let Ok(rd) = fs::read_dir(&bus_dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.extension().and_then(|s| s.to_str()) == Some("json") {
                        if let Some(name) = p.file_stem().and_then(|s| s.to_str()) {
                            tasks.push(name.to_string());
                        }
                    }
                }
            }
            tasks.sort();
            println!("@fe:bus{}", json!({ "active_tasks": tasks }));
            0
        }
    }
}
