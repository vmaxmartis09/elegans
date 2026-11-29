#[path = "update.rs"]
mod update;

use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::json;
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use walkdir::WalkDir;

pub use update::run_update;

static RE_ENV_USE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"\b(?:process\.env|import\.meta\.env)\.([A-Z][A-Z0-9_]{2,})\b").unwrap()
});
static RE_SECRET_VALUE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?:sk-[a-zA-Z0-9]{20,}|ghp_[a-zA-Z0-9]{30,}|glpat-[a-zA-Z0-9\-_]{20,}|AIza[0-9A-Za-z\-_]{35}|xox[baprs]-[0-9a-zA-Z\-]{10,})").unwrap()
});

pub fn detect_preferred_browser() -> String {
    let candidates = [
        "/Applications/Ego Lite.app/Contents/MacOS/ego-browser",
        "/Applications/Ego.app/Contents/MacOS/ego-browser",
    ];
    for c in &candidates {
        if Path::new(c).exists() {
            return "ego-lite".to_string();
        }
    }
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        let win_ego = PathBuf::from(local_app).join("ego/active_version_dir/ego-browser.exe");
        if win_ego.exists() {
            return "ego-lite".to_string();
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let local_ego = PathBuf::from(home).join(".local/share/ego/active_version_dir/ego-browser");
        if local_ego.exists() {
            return "ego-lite".to_string();
        }
    }
    if Command::new("which")
        .arg("ego-browser")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        return "ego-lite".to_string();
    }
    "agy-builtin-browser".to_string()
}

pub fn run_browser_bridge() -> i32 {
    let engine = detect_preferred_browser();
    let out = json!({
        "engine": engine,
        "priority": ["1:ego-lite(protect-Dad-and-Main-Vmax)", "2:agy-builtin-browser(subagent:browser)", "3:playwright-mcp(140+devices)"],
        "protected_spaces": ["Dad", "Main Vmax"]
    });
    println!("@fe:browser{}", out);
    0
}

fn parse_env_keys(path: &Path) -> HashSet<String> {
    let mut keys = HashSet::new();
    if let Ok(raw) = fs::read_to_string(path) {
        for line in raw.lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            if let Some((k, _)) = t.split_once('=') {
                keys.insert(k.trim().to_string());
            }
        }
    }
    keys
}

pub fn run_env_guard(args: &[String]) -> i32 {
    let root = crate::router::detect_workspace_root();
    let agy = args.iter().any(|arg| arg == "--agy");
    let target = args
        .iter()
        .find(|arg| arg.as_str() != "--agy")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.clone());

    let mut used_keys: HashSet<String> = HashSet::new();
    let mut public_secret_leaks: Vec<String> = Vec::new();
    let mut hardcoded_secrets: Vec<String> = Vec::new();

    for entry in WalkDir::new(&target).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let p = entry.path();
        let p_str = p.to_string_lossy().replace('\\', "/");
        if p_str.contains("node_modules")
            || p_str.contains("/.next")
            || p_str.contains("/target/")
            || p_str.contains("/.git/")
        {
            continue;
        }
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !matches!(ext, "ts" | "tsx" | "js" | "mjs" | "vue" | "svelte" | "astro") {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(p) {
            for cap in RE_ENV_USE.captures_iter(&raw) {
                if let Some(m) = cap.get(1) {
                    let key = m.as_str().to_string();
                    let is_pub = key.starts_with("NEXT_PUBLIC_")
                        || key.starts_with("VITE_")
                        || key.starts_with("NUXT_PUBLIC_");
                    let looks_secret = key.contains("SECRET")
                        || key.contains("PRIVATE")
                        || key.contains("SERVICE_ROLE")
                        || key.contains("PASSWORD");
                    if is_pub && looks_secret {
                        public_secret_leaks.push(format!("{p_str}:{key}"));
                    }
                    if key != "NODE_ENV" {
                        used_keys.insert(key);
                    }
                }
            }
            if RE_SECRET_VALUE.is_match(&raw) {
                hardcoded_secrets.push(p_str);
            }
        }
    }

    let env_local = parse_env_keys(&root.join(".env"))
        .into_iter()
        .chain(parse_env_keys(&root.join(".env.local")))
        .chain(parse_env_keys(&root.join("tool/dashboard/.env.local")))
        .collect::<HashSet<_>>();
    let env_example = parse_env_keys(&root.join(".env.example"))
        .into_iter()
        .chain(parse_env_keys(&root.join("tool/dashboard/.env.example")))
        .collect::<HashSet<_>>();

    let missing_in_example: Vec<String> = used_keys.difference(&env_example).cloned().collect();
    let ok = public_secret_leaks.is_empty() && hardcoded_secrets.is_empty();

    let out = json!({
        "ok": ok,
        "used_env_count": used_keys.len(),
        "defined_local_count": env_local.len(),
        "public_secret_leaks": public_secret_leaks,
        "hardcoded_secret_files": hardcoded_secrets,
        "undocumented_in_example": missing_in_example
    });
    if agy {
        let response = if ok {
            json!({"decision": "allow"})
        } else {
            json!({"decision": "deny", "reason": "Elegans detected a potential secret exposure. Run fe-core env-guard for details."})
        };
        println!("{response}");
        return 0;
    }
    println!("@fe:env{}", out);
    if ok { 0 } else { 1 }
}

fn sync_pair(src: &Path, dst: &Path, check_only: bool, drift: &mut usize, synced: &mut usize) {
    let a = fs::read(src).ok();
    let b = fs::read(dst).ok();
    match (a, b) {
        (Some(av), Some(bv)) if av == bv => {}
        (Some(av), _) => {
            *drift += 1;
            if !check_only {
                if let Some(p) = dst.parent() {
                    let _ = fs::create_dir_all(p);
                }
                if fs::write(dst, av).is_ok() {
                    *synced += 1;
                }
            }
        }
        (None, Some(bv)) => {
            *drift += 1;
            if !check_only {
                if let Some(p) = src.parent() {
                    let _ = fs::create_dir_all(p);
                }
                if fs::write(src, bv).is_ok() {
                    *synced += 1;
                }
            }
        }
        (None, None) => {
            *drift += 1;
        }
    }
}

fn collect_relative_files(base: &Path) -> BTreeSet<PathBuf> {
    let mut out = BTreeSet::new();
    if !base.exists() {
        return out;
    }
    for entry in WalkDir::new(base).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        if entry.file_name().to_str() == Some(".DS_Store") {
            continue;
        }
        if let Ok(rel) = entry.path().strip_prefix(base) {
            out.insert(rel.to_path_buf());
        }
    }
    out
}

fn agy_agent(name: &str, source: &str) -> Option<String> {
    let source = source.replace("\r\n", "\n");
    let source = source.strip_prefix("---\n")?;
    let (frontmatter, body) = source.split_once("\n---\n")?;
    let mut tools = vec!["view_file", "list_dir", "grep_search", "run_command", "command_status"];
    match name {
        "fe_senior_dev.md" => tools.extend(["write_to_file", "replace_file_content", "multi_replace_file_content"]),
        "fe_qa_tester.md" | "fe_ui_ux_critic.md" | "fe_design_scout.md" => {
            tools.extend(["write_to_file", "browser_subagent"]);
        }
        _ => {}
    }
    let model = frontmatter.replace("\nmodel: sonnet", "\nmodel: inherit");
    Some(format!("---\n{model}\ntools: [{}]\n---\n{body}", tools.join(", ")))
}

pub fn run_sync(args: &[String]) -> i32 {
    let check_only = args.iter().any(|a| a == "--check");
    let root = crate::router::detect_workspace_root();

    let claude_agents = root.join(".claude/agents");
    let plugin_agents = root.join(".agents/plugins/fe-master-team/agents");
    let _ = fs::create_dir_all(&claude_agents);
    let _ = fs::create_dir_all(&plugin_agents);

    let mut drift = 0usize;
    let mut synced = 0usize;

    let agent_files = [
        "fe_senior_dev.md",
        "fe_qa_tester.md",
        "fe_code_auditor.md",
        "fe_ui_ux_critic.md",
        "fe_devops_deployer.md",
        "fe_design_scout.md",
    ];

    let agy_agents = root.join(".agents/agents");
    for name in &agent_files {
        let source = claude_agents.join(name);
        sync_pair(&source, &plugin_agents.join(name), check_only, &mut drift, &mut synced);
        if agy_agents.is_dir() {
            let agent = fs::read_to_string(&source).ok().and_then(|source| agy_agent(name, &source));
            let path = agy_agents.join(name);
            if let Some(agent) = agent {
                if fs::read_to_string(&path).ok().as_deref() != Some(&agent) {
                    drift += 1;
                    if !check_only {
                        if let Err(e) = crate::bus_verdict::write_atomic(&path, agent.as_bytes()) {
                            eprintln!("Cannot sync AGY agent {name}: {e}");
                            return 1;
                        }
                        synced += 1;
                    }
                }
            } else if source.is_file() {
                eprintln!("Cannot read AGY agent frontmatter for {name}");
                return 1;
            }
        }
    }

    // Sync complete skill directories (including references/, assets/, scripts/) between ai/skills and .claude/skills
    let ai_skills = root.join("ai/skills");
    let claude_skills = root.join(".claude/skills");
    let mut all_rel = collect_relative_files(&ai_skills);
    all_rel.extend(collect_relative_files(&claude_skills));
    for rel in &all_rel {
        sync_pair(
            &ai_skills.join(rel),
            &claude_skills.join(rel),
            check_only,
            &mut drift,
            &mut synced,
        );
    }

    let skill_count = fs::read_dir(&ai_skills)
        .map(|rd| rd.flatten().filter(|e| e.path().is_dir()).count())
        .unwrap_or(0);

    let ok = if check_only { drift == 0 } else { true };
    println!(
        "@fe:sync{}",
        json!({
            "mode": if check_only { "check" } else { "apply" },
            "ok": ok,
            "drift": drift,
            "synced": synced,
            "agents": agent_files.len(),
            "skills": skill_count,
            "skill_files": all_rel.len()
        })
    );
    if check_only && drift > 0 { 1 } else { 0 }
}

#[cfg(test)]
mod agy_tests {
    use super::agy_agent;

    #[test]
    fn agy_agent_gets_terminal_tools_and_host_model_without_changing_body() {
        let source = "---\r\nname: fe_devops_deployer\r\nmodel: sonnet\r\n---\r\nBody\r\n";
        let rendered = agy_agent("fe_devops_deployer.md", source).unwrap();
        assert!(rendered.contains("\nmodel: inherit\n"));
        assert!(rendered.contains("run_command"));
        assert!(rendered.ends_with("\n---\nBody\n"));
    }
}
