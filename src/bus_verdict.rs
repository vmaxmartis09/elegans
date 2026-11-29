#[path = "bus_qa.rs"]
mod qa;
#[path = "bus_store.rs"]
mod store;

use serde::Deserialize;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

pub use qa::run_qa_filter;
pub use store::run_bus;
pub(crate) use store::{valid_task_id, write_atomic};

#[derive(Deserialize)]
struct FeVerdict {
    id: String,
    ag: String,
    st: Status,
    #[serde(default)]
    p0: usize,
    #[allow(dead_code)]
    #[serde(default)]
    p1: usize,
    #[serde(default)]
    fix: Vec<String>,
    #[serde(default)]
    not_tested: Vec<String>,
    #[serde(default)]
    evidence: Vec<String>,
}

#[derive(Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
enum Status {
    Pass,
    Fail,
    Blocked,
}

impl Status {
    fn label(&self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Fail => "FAIL",
            Self::Blocked => "BLOCKED",
        }
    }
}

#[derive(Deserialize)]
struct Plan {
    task_id: Option<String>,
    #[serde(default)]
    agents: Vec<String>,
}

struct Requirement {
    task_id: Option<String>,
    agents: BTreeSet<&'static str>,
}

fn agent_role(name: &str) -> Result<&'static str, String> {
    match name.strip_prefix("fe_").unwrap_or(name) {
        "design_scout" => Ok("design_scout"),
        "senior_dev" => Ok("senior_dev"),
        "qa_tester" => Ok("qa_tester"),
        "code_auditor" => Ok("code_auditor"),
        "ui_ux_critic" => Ok("ui_ux_critic"),
        "devops_deployer" => Ok("devops_deployer"),
        _ => Err(format!("unknown agent: {name}")),
    }
}

fn parse_plan(raw: &str) -> Result<Plan, serde_json::Error> {
    if let Some(line) = raw
        .lines()
        .find_map(|line| line.trim().strip_prefix("@fe:ctx"))
    {
        serde_json::from_str(line)
    } else {
        serde_json::from_str(raw)
    }
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .map(|s| s.as_str())
}

fn collect_required(report: &Path, args: &[String]) -> Result<Requirement, String> {
    let mut agents = BTreeSet::new();
    let mut task_id = flag_value(args, "--task-id").map(|s| s.to_string());

    if task_id
        .as_deref()
        .is_some_and(|id| !store::valid_task_id(id))
    {
        return Err("invalid task ID".to_owned());
    }
    if let Some(req) = flag_value(args, "--require") {
        for raw in req.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()) {
            agents.insert(agent_role(raw)?);
        }
    }

    let plan_candidates: Vec<PathBuf> = if let Some(p) = flag_value(args, "--plan") {
        vec![PathBuf::from(p)]
    } else {
        let base_dir = report.parent().unwrap_or_else(|| Path::new("."));
        let mut cands = vec![base_dir.join("route.json")];
        if let Some(tid) = &task_id {
            cands.push(
                crate::router::detect_workspace_root()
                    .join("ai/state/routes")
                    .join(format!("{tid}.json")),
            );
        }
        cands
    };

    let explicit_plan = flag_value(args, "--plan").is_some();
    for candidate in plan_candidates {
        if !candidate.exists() {
            if explicit_plan {
                return Err(format!("cannot read plan file {}", candidate.display()));
            }
            continue;
        }
        let raw = fs::read_to_string(&candidate)
            .map_err(|e| format!("cannot read plan {}: {e}", candidate.display()))?;
        let plan =
            parse_plan(&raw).map_err(|e| format!("invalid plan {}: {e}", candidate.display()))?;
        if let Some(plan_id) = plan.task_id {
            if !store::valid_task_id(&plan_id) || task_id.as_ref().is_some_and(|id| id != &plan_id)
            {
                return Err("task ID does not match the route plan".to_owned());
            }
            task_id = Some(plan_id);
        }
        for ag in &plan.agents {
            agents.insert(agent_role(ag)?);
        }
        break;
    }

    Ok(Requirement { task_id, agents })
}

fn is_valid_png(path: &Path) -> bool {
    const PNG_SIG: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    let mut header = [0u8; 8];
    f.read_exact(&mut header).is_ok() && header == PNG_SIG
}

fn resolve_evidence_path(base_dir: &Path, root: &Path, ev: &str) -> Result<PathBuf, String> {
    let rel = Path::new(ev);
    if ev.is_empty()
        || rel.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(format!("unsafe evidence path outside workspace: {ev}"));
    }
    let in_base = base_dir.join(rel);
    if in_base.is_file() {
        return Ok(in_base);
    }
    let in_root = root.join(rel);
    if in_root.is_file() {
        return Ok(in_root);
    }
    Err(format!("missing evidence file {ev}"))
}

pub fn run_verdict(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--schema") {
        println!(
            "@fe:verdict{{\"id\":\"T01\",\"ag\":\"senior_dev|qa_tester|code_auditor|ui_ux_critic|devops_deployer|design_scout\",\"st\":\"PASS|FAIL|BLOCKED\",\"p0\":0,\"p1\":0,\"fix\":[],\"not_tested\":[],\"evidence\":[\"screenshots/desktop.png\"]}}"
        );
        return 0;
    }

    let file = match args.first().filter(|a| !a.starts_with("--")) {
        Some(f) => f,
        None => {
            eprintln!("Usage: fe-core verdict <report.md> [--plan <route.json> | --require <agents>] [--task-id <id>]");
            return 1;
        }
    };

    let raw = match fs::read_to_string(file) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("@fe:verdict_err{{\"msg\":\"Cannot read {file}: {e}\"}}");
            return 1;
        }
    };

    let report_path = Path::new(file);
    let base_dir = report_path.parent().unwrap_or_else(|| Path::new("."));
    let root = crate::router::detect_workspace_root();
    let mut errors = Vec::new();

    let req = match collect_required(report_path, args) {
        Ok(r) => r,
        Err(e) => {
            errors.push(e);
            Requirement {
                task_id: None,
                agents: BTreeSet::new(),
            }
        }
    };

    let mut parsed_verdicts: Vec<(usize, &'static str, FeVerdict)> = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if let Some(json_part) = trimmed.strip_prefix("@fe:verdict") {
            match serde_json::from_str::<FeVerdict>(json_part) {
                Ok(v) => match agent_role(&v.ag) {
                    Ok(role) => parsed_verdicts.push((idx + 1, role, v)),
                    Err(e) => errors.push(format!("line {}: {e}", idx + 1)),
                },
                Err(e) => errors.push(format!("line {}: invalid @fe:verdict JSON: {e}", idx + 1)),
            }
        }
    }

    let active_verdicts: Vec<(usize, &'static str, FeVerdict)> = if let Some(tid) = &req.task_id {
        parsed_verdicts
            .into_iter()
            .filter(|(_, _, v)| v.id == *tid)
            .collect()
    } else {
        let distinct_ids: BTreeSet<&str> = parsed_verdicts
            .iter()
            .map(|(_, _, v)| v.id.as_str())
            .collect();
        if distinct_ids.len() > 1 {
            errors.push(format!(
                "multiple task_ids found ({}) — specify --task-id or --plan",
                distinct_ids.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }
        parsed_verdicts
    };

    if active_verdicts.is_empty() {
        if let Some(tid) = &req.task_id {
            errors.push(format!("no @fe:verdict packet found for task_id '{tid}'"));
        } else {
            errors.push("no @fe:verdict packet found".to_string());
        }
    }

    let mut latest_by_role: BTreeMap<&'static str, &FeVerdict> = BTreeMap::new();
    for (_, role, v) in &active_verdicts {
        latest_by_role.insert(*role, v);
    }

    for (role, v) in &latest_by_role {
        if !store::valid_task_id(&v.id) {
            errors.push(format!("{role}: invalid task id"));
        }
        if v.st == Status::Pass && (v.p0 > 0 || !v.fix.is_empty() || !v.not_tested.is_empty()) {
            errors.push(format!("{role}: PASS cannot have p0/fix/not_tested"));
        }
        if v.st != Status::Pass {
            errors.push(format!("agent {role} verdict is {}", v.st.label()));
        }
        if *role == "qa_tester" && v.st == Status::Pass && v.evidence.is_empty() {
            errors.push("qa_tester: PASS requires evidence".to_owned());
        }
        for ev in &v.evidence {
            match resolve_evidence_path(base_dir, &root, ev) {
                Ok(real_p) => {
                    if real_p.extension().and_then(|e| e.to_str()) == Some("png")
                        && !is_valid_png(&real_p)
                    {
                        errors.push(format!("{role}: corrupted PNG magic bytes in {ev}"));
                    }
                }
                Err(e) => errors.push(format!("{role}: {e}")),
            }
        }
    }

    for r in &req.agents {
        if !latest_by_role.contains_key(r) {
            errors.push(format!("missing verdict from required agent {r}"));
        }
    }

    if req.agents.is_empty() {
        errors
            .push("missing required roster: provide --plan, --require, or route.json".to_string());
    }

    let ok = errors.is_empty();
    println!(
        "@fe:gate{}",
        json!({
            "ok": ok,
            "task_id": req.task_id,
            "verdicts_found": active_verdicts.len(),
            "required": req.agents.into_iter().collect::<Vec<_>>(),
            "errors": errors
        })
    );
    if ok {
        0
    } else {
        1
    }
}
