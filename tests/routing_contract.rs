use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempWorkspace {
    path: PathBuf,
}

impl TempWorkspace {
    fn new(prefix: &str) -> Self {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("elegans-test-{prefix}-{}-{id}", std::process::id()));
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

fn packet(output: &Output) -> Value {
    assert!(
        output.status.success(),
        "command failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout
        .lines()
        .find_map(|l| l.strip_prefix("@fe:ctx"))
        .expect("missing @fe:ctx line");
    serde_json::from_str(line).expect("invalid @fe:ctx JSON")
}

fn has_item(pkt: &Value, field: &str, expected: &str) -> bool {
    pkt[field]
        .as_array()
        .is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some(expected)))
}

#[test]
fn react_dashboard_does_not_trigger_showroom_or_scout() {
    let ws = TempWorkspace::new("react-crm");
    let pkt = packet(&run(
        ws.path(),
        &[
            "route",
            "--prompt",
            "Thiết kế lại dashboard react crm có filter và modal",
        ],
        None,
    ));
    assert_eq!(pkt["lane"], "FE-MASTER-BUILD");
    assert_eq!(pkt["stack"], "react19");
    assert_eq!(pkt["genre"], "crm-erp-saas");
    assert!(!has_item(&pkt, "agents", "fe_design_scout"));
    assert!(has_item(&pkt, "agents", "fe_ui_ux_critic"));
    assert!(has_item(&pkt, "agents", "fe_senior_dev"));
    assert!(!has_item(&pkt, "skills", "fe-showroom-cloner"));
    assert!(pkt.get("pony").is_none());
    assert!(pkt.get("execution_plan").is_none());
}

#[test]
fn dotted_framework_name_survives_intent_filtering() {
    let ws = TempWorkspace::new("dotted-stack");
    let route = packet(&run(
        ws.path(),
        &[
            "route",
            "--prompt",
            "Dựng frontend React Next.js responsive dashboard",
        ],
        None,
    ));
    assert_eq!(route["stack"], "nextjs15-react19");
    assert_eq!(route["genre"], "enterprise-dashboard-bi");
}

#[test]
fn short_vietnamese_fixes_stay_in_thunder_and_strip_paths() {
    let ws = TempWorkspace::new("thunder");
    for prompt in [
        "Đổi màu nút trong src/router.rs",
        "Sửa lỗi nút checkout",
        "Đổi màu nút",
    ] {
        let pkt = packet(&run(ws.path(), &["route", "--prompt", prompt], None));
        assert_eq!(pkt["lane"], "FE-THUNDER", "prompt={prompt}: {pkt}");
        assert_eq!(pkt["agents"], json!(["fe_senior_dev"]));
        assert_eq!(pkt["skills"], json!(["fe-tonadus"]));
    }
}

#[test]
fn specialist_lanes_only_select_relevant_skills() {
    let ws = TempWorkspace::new("skills");
    let deploy = packet(&run(
        ws.path(),
        &["route", "--prompt", "Deploy Vercel"],
        None,
    ));
    assert_eq!(deploy["lane"], "FE-DEPLOY");
    assert_eq!(
        deploy["skills"],
        json!(["fe-tonadus", "fe-multi-cloud-deploy"])
    );
    assert!(deploy.get("solution_archetype").is_none());

    let wcag = packet(&run(
        ws.path(),
        &["route", "--prompt", "Audit accessibility WCAG"],
        None,
    ));
    assert_eq!(wcag["lane"], "FE-AUDIT-QA");
    assert!(!has_item(&wcag, "skills", "design-taste-frontend"));
    assert!(has_item(&wcag, "skills", "fe-accessibility-wcag"));
    assert!(has_item(&wcag, "skills", "fe-code-quality-gate"));
    assert!(has_item(&wcag, "skills", "fe-qa-responsive-emu"));
    assert!(wcag.get("solution_archetype").is_none());

    let sec = packet(&run(
        ws.path(),
        &["route", "--prompt", "Audit security OWASP XSS"],
        None,
    ));
    assert!(has_item(&sec, "skills", "web-security-owasp"));

    let perf = packet(&run(
        ws.path(),
        &["route", "--prompt", "Audit performance LCP hydration"],
        None,
    ));
    assert!(has_item(&perf, "skills", "fe-performance-audit"));

    let nuxt = packet(&run(
        ws.path(),
        &["route", "--prompt", "Tạo trang landing page nuxt"],
        None,
    ));
    assert_eq!(nuxt["stack"], "nuxt3-vue3");
    assert!(!has_item(&nuxt, "skills", "vue3-nuxt-official"));
}

#[test]
fn agy_route_uses_single_system_message_and_per_conversation_dedupe() {
    let ws = TempWorkspace::new("agy");
    let out1 = run(
        ws.path(),
        &["route", "--agy"],
        Some(r#"{"prompt":"Đổi màu nút","conversationId":"conv-1"}"#),
    );
    assert!(out1.status.success());
    let v1: Value = serde_json::from_slice(&out1.stdout).unwrap();
    assert!(v1["injectSteps"][0]["systemMessage"]["systemMessage"].is_string());

    // Same conversation + same prompt -> deduplicated
    let out1_dup = run(
        ws.path(),
        &["route", "--agy"],
        Some(r#"{"prompt":"Đổi màu nút","conversationId":"conv-1"}"#),
    );
    assert_eq!(String::from_utf8_lossy(&out1_dup.stdout).trim(), "{}");

    // Different conversation + same prompt -> NOT clobbered by conv-1
    let out2 = run(
        ws.path(),
        &["route", "--agy"],
        Some(r#"{"prompt":"Đổi màu nút","conversationId":"conv-2"}"#),
    );
    let v2: Value = serde_json::from_slice(&out2.stdout).unwrap();
    assert!(v2["injectSteps"][0]["systemMessage"]["systemMessage"].is_string());
}

#[test]
fn route_task_id_links_with_verdict() {
    let ws = TempWorkspace::new("route-verdict");
    let routed = run(
        ws.path(),
        &["route", "--task-id", "T01", "--prompt", "Đổi màu nút"],
        None,
    );
    let pkt = packet(&routed);
    assert_eq!(pkt["task_id"], "T01");
    fs::write(ws.path().join("route.json"), &routed.stdout).unwrap();

    let report = ws.path().join("report.md");
    let mk = |tid: &str, ag: &str, st: &str| {
        format!("@fe:verdict{}\n", json!({"id": tid, "ag": ag, "st": st}))
    };

    // Normalized agent name ("fe_senior_dev" == "senior_dev") passes for matching task_id
    fs::write(&report, mk("T01", "fe_senior_dev", "PASS")).unwrap();
    assert!(run(ws.path(), &["verdict", "report.md"], None)
        .status
        .success());

    // Wrong task_id fails
    fs::write(&report, mk("T99", "senior_dev", "PASS")).unwrap();
    assert!(!run(ws.path(), &["verdict", "report.md"], None)
        .status
        .success());

    // Wrong agent fails
    fs::write(&report, mk("T01", "design_scout", "PASS")).unwrap();
    assert!(!run(ws.path(), &["verdict", "report.md"], None)
        .status
        .success());

    // FAIL status fails
    fs::write(&report, mk("T01", "senior_dev", "FAIL")).unwrap();
    assert!(!run(ws.path(), &["verdict", "report.md"], None)
        .status
        .success());
}
