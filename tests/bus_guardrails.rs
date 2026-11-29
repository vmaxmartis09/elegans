use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempWorkspace {
    path: PathBuf,
}

impl TempWorkspace {
    fn new(prefix: &str) -> Self {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("elegans-bus-{prefix}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ai")).unwrap();
        Self { path: dir }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_fe-core")
}

fn run(dir: &Path, args: &[&str], stdin_data: Option<&str>) -> Output {
    let mut cmd = Command::new(bin());
    cmd.args(args)
        .current_dir(dir)
        .env_remove("CLAUDE_PROJECT_DIR");
    if stdin_data.is_some() {
        cmd.stdin(Stdio::piped());
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    if let Some(input) = stdin_data {
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
    }
    child.wait_with_output().unwrap()
}

#[test]
fn concurrent_bus_writes_preserve_all_keys() {
    let ws = TempWorkspace::new("conc");
    let root = ws.path().to_path_buf();

    let handles: Vec<_> = (0..8)
        .map(|i| {
            let dir = root.clone();
            thread::spawn(move || {
                let key = format!("k_{i}");
                let val = format!("{{\"worker\":{i}}}");
                let out = run(&dir, &["bus", "put", "T_CONC", &key, &val], None);
                assert!(
                    out.status.success(),
                    "bus put failed: {}",
                    String::from_utf8_lossy(&out.stderr)
                );
            })
        })
        .collect();

    for h in handles {
        h.join().unwrap();
    }

    let dump = run(ws.path(), &["bus", "dump", "T_CONC"], None);
    assert!(dump.status.success());
    let doc: Value = serde_json::from_slice(&dump.stdout).unwrap();
    for i in 0..8 {
        let key = format!("k_{i}");
        assert_eq!(doc[&key]["worker"], json!(i), "missing key {key}: {doc}");
    }
}

#[test]
fn bus_rejects_path_traversal_task_id() {
    let ws = TempWorkspace::new("traversal");
    let out = run(ws.path(), &["bus", "put", "../evil", "k", "v"], None);
    assert!(!out.status.success());
}

#[test]
fn qa_filter_counts_all_errors_and_rejects_empty_input() {
    let ws = TempWorkspace::new("qa");
    let empty = run(ws.path(), &["qa-filter"], Some("   \n"));
    assert!(!empty.status.success());

    let clean = run(ws.path(), &["qa-filter"], Some("page loaded 200 OK\n"));
    assert!(clean.status.success());

    let mut log = String::new();
    for i in 0..7 {
        log.push_str(&format!("Error: console fail #{i}\n"));
    }
    for i in 0..6 {
        log.push_str(&format!("GET /api/item/{i} 500 Internal Server Error\n"));
    }
    let bad = run(ws.path(), &["qa-filter"], Some(&log));
    assert!(!bad.status.success());
    let line = String::from_utf8_lossy(&bad.stdout);
    let parsed: Value = serde_json::from_str(line.trim().strip_prefix("@fe:qa").unwrap()).unwrap();
    assert_eq!(parsed["st"], "FAIL");
    assert_eq!(parsed["console_err_count"], 7);
    assert_eq!(parsed["net_err_count"], 6);
    assert_eq!(parsed["console_sample"].as_array().unwrap().len(), 1);
    assert_eq!(parsed["net_sample"].as_array().unwrap().len(), 1);

    // 12 identical network error lines collapse into 1 deduplicated bucket with count = 12
    let dup_log = "GET /api/x 500 Internal Server Error\n".repeat(12);
    let dup = run(ws.path(), &["qa-filter"], Some(&dup_log));
    assert!(!dup.status.success());
    let dup_line = String::from_utf8_lossy(&dup.stdout);
    let dup_parsed: Value =
        serde_json::from_str(dup_line.trim().strip_prefix("@fe:qa").unwrap()).unwrap();
    assert_eq!(dup_parsed["console_err_count"], 0);
    assert_eq!(dup_parsed["net_err_count"], 12);
    assert_eq!(dup_parsed["net_sample"].as_array().unwrap().len(), 1);
    assert_eq!(dup_parsed["net_sample"][0]["count"], 12);
}

#[test]
fn verdict_requires_explicit_or_planned_roster() {
    let ws = TempWorkspace::new("roster");
    let report = ws.path().join("report.md");
    fs::write(
        &report,
        "@fe:verdict{\"id\":\"T1\",\"ag\":\"senior_dev\",\"st\":\"PASS\",\"p0\":0,\"p1\":0,\"fix\":[],\"not_tested\":[],\"evidence\":[]}\n",
    )
    .unwrap();
    // Without --plan, route.json, or --require, verdict must fail-closed
    assert!(!run(ws.path(), &["verdict", "report.md"], None)
        .status
        .success());
    // With --require senior_dev, it passes
    assert!(run(
        ws.path(),
        &["verdict", "report.md", "--require", "senior_dev"],
        None
    )
    .status
    .success());
}

#[test]
fn verdict_checks_png_signature_and_workspace_evidence_boundary() {
    let ws = TempWorkspace::new("png");
    let shots = ws.path().join("screenshots");
    fs::create_dir_all(&shots).unwrap();

    // Real 8-byte PNG header
    fs::write(
        shots.join("ok.png"),
        [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00],
    )
    .unwrap();
    // Corrupt PNG
    fs::write(shots.join("bad.png"), b"not a png").unwrap();

    let report = ws.path().join("report.md");
    fs::write(
        &report,
        "@fe:verdict{\"id\":\"T1\",\"ag\":\"qa_tester\",\"st\":\"PASS\",\"p0\":0,\"p1\":0,\"fix\":[],\"not_tested\":[],\"evidence\":[\"screenshots/ok.png\"]}\n",
    )
    .unwrap();
    assert!(run(
        ws.path(),
        &["verdict", "report.md", "--require", "qa_tester"],
        None
    )
    .status
    .success());

    // Corrupt PNG fails
    fs::write(
        &report,
        "@fe:verdict{\"id\":\"T1\",\"ag\":\"qa_tester\",\"st\":\"PASS\",\"p0\":0,\"p1\":0,\"fix\":[],\"not_tested\":[],\"evidence\":[\"screenshots/bad.png\"]}\n",
    )
    .unwrap();
    assert!(!run(
        ws.path(),
        &["verdict", "report.md", "--require", "qa_tester"],
        None
    )
    .status
    .success());

    // Path traversal fails
    fs::write(
        &report,
        "@fe:verdict{\"id\":\"T1\",\"ag\":\"qa_tester\",\"st\":\"PASS\",\"p0\":0,\"p1\":0,\"fix\":[],\"not_tested\":[],\"evidence\":[\"../secret.png\"]}\n",
    )
    .unwrap();
    assert!(!run(
        ws.path(),
        &["verdict", "report.md", "--require", "qa_tester"],
        None
    )
    .status
    .success());
}

#[test]
fn sync_copies_nested_skill_files_and_ignores_ds_store() {
    let ws = TempWorkspace::new("sync");
    let claude_agents = ws.path().join(".claude/agents");
    fs::create_dir_all(&claude_agents).unwrap();
    for ag in [
        "fe_senior_dev.md",
        "fe_qa_tester.md",
        "fe_code_auditor.md",
        "fe_ui_ux_critic.md",
        "fe_devops_deployer.md",
        "fe_design_scout.md",
    ] {
        fs::write(claude_agents.join(ag), format!("# {ag}\n")).unwrap();
    }

    let skill_ref = ws.path().join("ai/skills/design-taste-frontend/references");
    fs::create_dir_all(&skill_ref).unwrap();
    fs::write(
        ws.path().join("ai/skills/design-taste-frontend/SKILL.md"),
        "# Skill\n",
    )
    .unwrap();
    fs::write(skill_ref.join("copy.md"), "# Copy guide\n").unwrap();
    fs::write(ws.path().join("ai/skills/.DS_Store"), "junk").unwrap();

    // Check detects drift before sync
    assert!(!run(ws.path(), &["sync", "--check"], None).status.success());

    // Apply sync
    assert!(run(ws.path(), &["sync"], None).status.success());
    assert!(ws
        .path()
        .join(".claude/skills/design-taste-frontend/references/copy.md")
        .is_file());
    assert!(!ws.path().join(".claude/skills/.DS_Store").exists());

    // Check passes after sync
    assert!(run(ws.path(), &["sync", "--check"], None).status.success());
}

#[test]
fn broken_bus_record_is_preserved_and_reported() {
    let ws = TempWorkspace::new("broken-bus");
    let dir = ws.path().join("ai/state/bus");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("T01.json");
    fs::write(&path, "{bad-record").unwrap();
    assert!(!run(ws.path(), &["bus", "get", "T01", "brief"], None)
        .status
        .success());
    assert!(!run(ws.path(), &["bus", "put", "T01", "brief", "{}"], None)
        .status
        .success());
    assert_eq!(fs::read_to_string(path).unwrap(), "{bad-record");
}

#[test]
fn saved_plan_preserves_task_and_roles_and_qa_requires_evidence() {
    let ws = TempWorkspace::new("strict-plan");
    fs::write(
        ws.path().join("route.json"),
        r#"{"task_id":"T1","agents":["qa_tester","senior_dev"]}"#,
    )
    .unwrap();
    fs::write(
        ws.path().join("report.md"),
        "@fe:verdict{\"id\":\"T1\",\"ag\":\"qa_tester\",\"st\":\"PASS\",\"evidence\":[]}\n",
    )
    .unwrap();
    let verdict = run(
        ws.path(),
        &["verdict", "report.md", "--require", "qa_tester"],
        None,
    );
    assert!(!verdict.status.success());
    let diagnostic = String::from_utf8_lossy(&verdict.stdout);
    assert!(
        diagnostic.contains("PASS requires evidence"),
        "{diagnostic}"
    );
    assert!(
        diagnostic.contains("required agent senior_dev"),
        "{diagnostic}"
    );
    let other_task = run(
        ws.path(),
        &["verdict", "report.md", "--task-id", "T2"],
        None,
    );
    assert!(!other_task.status.success());
    assert!(String::from_utf8_lossy(&other_task.stdout).contains("task ID does not match"));
}
