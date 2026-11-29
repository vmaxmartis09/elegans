use serde::Serialize;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Serialize)]
pub struct SurgicalTarget {
    pub file: String,
    pub range: &'static str,
}

#[derive(Debug, Serialize)]
pub struct RoutePacket {
    pub lane: String,
    pub stack: String,
    pub genre: String,
    pub seo: String,
    pub browser: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    pub agents: Vec<String>,
    pub skills: Vec<String>,
    pub surgical_files: Vec<SurgicalTarget>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solution_archetype: Option<&'static str>,
    pub reuse: Vec<String>,
}

pub fn detect_workspace_root() -> PathBuf {
    if let Ok(dir) = std::env::var("CLAUDE_PROJECT_DIR") {
        let p = PathBuf::from(dir);
        if p.exists() {
            return p;
        }
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut cur = cwd.as_path();
    loop {
        if cur.join("ai").exists() || cur.join(".claude").exists() || cur.join(".git").exists() {
            return cur.to_path_buf();
        }
        match cur.parent() {
            Some(p) => cur = p,
            None => return cwd,
        }
    }
}

/// Match complete terms (including multi-word Vietnamese phrases) with identifier boundaries.
fn has(text: &str, terms: &[&str]) -> bool {
    let is_ident = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    terms.iter().any(|term| {
        text.match_indices(term).any(|(start, _)| {
            !text[..start].chars().next_back().is_some_and(is_ident)
                && !text[start + term.len()..]
                    .chars()
                    .next()
                    .is_some_and(is_ident)
        })
    })
}

/// Strip file paths, source/asset filenames, and URLs so path tokens don't trigger intent rules.
fn intent_text(text: &str) -> String {
    text.split_whitespace()
        .filter(|raw| {
            let w = raw.trim_matches(|c: char| !c.is_alphanumeric() && c != '/');
            if matches!(w, "next.js" | "three.js") {
                return true;
            }
            let ext = w.rsplit_once('.').map(|(_, e)| e);
            let is_file = matches!(
                ext,
                Some(
                    "tsx"
                        | "jsx"
                        | "ts"
                        | "js"
                        | "mjs"
                        | "css"
                        | "scss"
                        | "svg"
                        | "png"
                        | "jpg"
                        | "webp"
                        | "rs"
                        | "md"
                        | "json"
                        | "html"
                        | "vue"
                        | "svelte"
                        | "astro"
                )
            );
            !(is_file || w.contains("://") || (w.contains('/') && w != "ui/ux" && w != "ux/ui"))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn detect_stack(root: &Path, intent_lc: &str) -> String {
    if has(intent_lc, &["nuxt", "nuxt3", "nuxt4"]) {
        return "nuxt3-vue3".to_string();
    }
    if has(intent_lc, &["vue", "vue3"]) {
        return "vue3".to_string();
    }
    if has(intent_lc, &["svelte", "sveltekit", "svelte5"]) {
        return "svelte5-kit".to_string();
    }
    if has(intent_lc, &["astro", "astro5"]) {
        return "astro5".to_string();
    }
    if has(
        intent_lc,
        &["next", "nextjs", "next.js", "rsc", "app router"],
    ) {
        return "nextjs15-react19".to_string();
    }
    if has(intent_lc, &["react", "react19"]) {
        return "react19".to_string();
    }

    let pkg_candidates = [
        root.join("tool/dashboard/package.json"),
        root.join("package.json"),
    ];
    for pkg in &pkg_candidates {
        if let Ok(raw) = fs::read_to_string(pkg) {
            if raw.contains("\"nuxt\"") {
                return "nuxt3-vue3".to_string();
            }
            if raw.contains("\"svelte\"") {
                return "svelte5-kit".to_string();
            }
            if raw.contains("\"astro\"") {
                return "astro5".to_string();
            }
            if raw.contains("\"next\"") {
                return "nextjs15-react19".to_string();
            }
            if raw.contains("\"vue\"") {
                return "vue3".to_string();
            }
            if raw.contains("\"react\"") {
                return "react19".to_string();
            }
        }
    }
    "nextjs15-react19".to_string()
}

fn is_showroom(text: &str) -> bool {
    has(
        text,
        &[
            "showroom",
            "card-swap",
            "cardswap",
            "fe-showroom-cloner",
            "giá treo",
            "tủ đồ",
            "bánh xe sản phẩm",
        ],
    ) || (has(text, &["clone", "replicate", "tái tạo", "sao chép"])
        && has(
            text,
            &[
                "website", "site", "page", "landing", "web", "trang", "framer", "rea",
            ],
        ))
}

pub fn classify_genre(intent_lc: &str) -> (&'static str, &'static str) {
    if is_showroom(intent_lc) {
        return ("interactive-3d-showroom-clone", "full-public-seo");
    }
    if has(
        intent_lc,
        &[
            "crm",
            "erp",
            "kanban",
            "datatable",
            "bảng dữ liệu",
            "quản lý khách hàng",
        ],
    ) {
        return ("crm-erp-saas", "internal");
    }
    if has(
        intent_lc,
        &[
            "shop",
            "ecommerce",
            "e-commerce",
            "giỏ hàng",
            "checkout",
            "stripe",
            "payos",
            "bán hàng",
        ],
    ) {
        return ("ecommerce-marketplace", "full-public-seo");
    }
    if has(
        intent_lc,
        &[
            "3d",
            "webgl",
            "three.js",
            "r3f",
            "gsap",
            "scrollytelling",
            "awwwards",
        ],
    ) {
        return ("creative-3d-scrollytelling", "full-public-seo");
    }
    if has(
        intent_lc,
        &[
            "landing",
            "hero",
            "marketing",
            "trang chủ",
            "waitlist",
            "pricing",
        ],
    ) {
        return ("landing-growth-funnel", "full-public-seo");
    }
    if has(
        intent_lc,
        &["blog", "docs", "lms", "khóa học", "tin tức", "mdx"],
    ) {
        return ("content-blog-docs-lms", "full-public-seo+llms.txt");
    }
    if has(
        intent_lc,
        &["canvas", "node", "reactflow", "xyflow", "studio"],
    ) {
        return ("interactive-canvas-studio", "internal");
    }
    if has(
        intent_lc,
        &["chat", "feed", "social", "cộng đồng", "messenger"],
    ) {
        return ("social-chat-realtime", "hybrid-seo");
    }
    ("enterprise-dashboard-bi", "internal")
}

pub fn classify_lane(intent_lc: &str) -> &'static str {
    if has(
        intent_lc,
        &[
            "tiếp quản",
            "take over",
            "làm chủ",
            "khám bệnh",
            "đọc hiểu dự án",
        ],
    ) {
        return "FE-MASTER-BUILD";
    }

    if has(
        intent_lc,
        &[
            "deploy",
            "vercel",
            "cloudflare",
            "wrangler",
            "netlify",
            "đóng gói",
        ],
    ) || intent_lc.contains(".env")
    {
        return "FE-DEPLOY";
    }

    if has(
        intent_lc,
        &[
            "review",
            "audit",
            "kiểm định",
            "sloplint",
            "test responsive",
            "qa",
        ],
    ) {
        return "FE-AUDIT-QA";
    }

    let major_build = is_showroom(intent_lc)
        || has(
            intent_lc,
            &[
                "build",
                "tạo",
                "dựng",
                "implement",
                "refactor",
                "redesign",
                "thiết kế",
                "dashboard",
                "crm",
                "erp",
                "landing",
                "scrollytelling",
                "awwwards",
            ],
        );
    if major_build {
        return "FE-MASTER-BUILD";
    }

    let word_count = intent_lc.split_whitespace().count();
    let dev_terms = has(
        intent_lc,
        &["code", "component", "page", "trang", "seo", "sửa", "fix"],
    );
    if dev_terms && word_count >= 7 {
        return "FE-MASTER-BUILD";
    }

    "FE-THUNDER"
}

fn is_safe_rel_path(rel: &str) -> bool {
    !rel.is_empty()
        && !rel.starts_with('/')
        && !rel.contains("..")
        && !rel.contains("@fe:")
        && rel.chars().all(|c| !c.is_control())
}

pub fn find_reusable_candidates(root: &Path, prompt_lc: &str) -> Vec<String> {
    let mut out = Vec::new();
    let search_dirs = [
        root.join("tool/dashboard/components/ui"),
        root.join("tool/dashboard/lib"),
        root.join("tool/dashboard/store"),
        root.join("src/components/ui"),
        root.join("components/ui"),
    ];

    let keywords: Vec<&str> = prompt_lc
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 4)
        .take(8)
        .collect();

    for dir in &search_dirs {
        if !dir.exists() {
            continue;
        }
        for entry in WalkDir::new(dir).max_depth(2).into_iter().flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let p = entry.path();
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            if !matches!(ext, "tsx" | "ts" | "vue" | "svelte" | "astro") {
                continue;
            }
            let rel = p
                .strip_prefix(root)
                .unwrap_or(p)
                .to_string_lossy()
                .replace('\\', "/");
            let name_lc = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();
            if is_safe_rel_path(&rel)
                && (keywords.iter().any(|k| name_lc.contains(k))
                    || matches!(
                        name_lc.as_str(),
                        "icons" | "button" | "card" | "confirm" | "preview" | "motion" | "reveal"
                    ))
            {
                if !out.contains(&rel) {
                    out.push(rel);
                }
            }
            if out.len() >= 6 {
                return out;
            }
        }
    }
    out
}

fn append_audit_specialist_skills(skills: &mut Vec<String>, intent_lc: &str) {
    let mut push_unique = |name: &str| {
        if !skills.iter().any(|x| x == name) {
            skills.push(name.to_string());
        }
    };
    if has(
        intent_lc,
        &[
            "wcag",
            "accessibility",
            "a11y",
            "aria",
            "contrast",
            "screen reader",
            "keyboard",
            "trợ năng",
            "tương phản",
            "bàn phím",
        ],
    ) {
        push_unique("fe-accessibility-wcag");
    }
    if has(
        intent_lc,
        &[
            "performance",
            "vitals",
            "cwv",
            "lcp",
            "cls",
            "inp",
            "memory leak",
            "hydration",
            "re-render",
            "rerender",
            "hiệu năng",
            "giật lag",
            "rò rỉ bộ nhớ",
        ],
    ) {
        push_unique("fe-performance-audit");
    }
    if has(
        intent_lc,
        &[
            "security",
            "owasp",
            "xss",
            "csp",
            "csrf",
            "iframe",
            "sanitize",
            "bảo mật",
            "lỗ hổng",
        ],
    ) {
        push_unique("web-security-owasp");
    }
}

pub fn select_skills(lane: &str, genre: &str, seo: &str, intent_lc: &str) -> Vec<String> {
    let mut s = vec!["fe-tonadus".to_string()];
    match lane {
        "FE-THUNDER" => {}
        "FE-DEPLOY" => {
            s.push("fe-multi-cloud-deploy".to_string());
        }
        "FE-AUDIT-QA" => {
            if has(
                intent_lc,
                &["ui", "ux", "ui/ux", "ux/ui", "slop", "thẩm mỹ", "design"],
            ) {
                s.push("vicieo-signature-ui".to_string());
            }
            if seo.contains("seo") || has(intent_lc, &["seo"]) {
                s.push("fe-seo-geo-master".to_string());
            }
            append_audit_specialist_skills(&mut s, intent_lc);
            s.push("fe-code-quality-gate".to_string());
            s.push("fe-qa-responsive-emu".to_string());
        }
        _ => {
            // FE-MASTER-BUILD
            s.push("design-taste-frontend".to_string());
            s.push("vicieo-signature-ui".to_string());
            s.push("multi-stack-fe-senior".to_string());
            if !genre.is_empty() {
                s.push(format!("web-genres-playbooks#{genre}"));
            }
            if genre == "interactive-3d-showroom-clone" || genre == "creative-3d-scrollytelling" {
                s.push("fe-showroom-cloner".to_string());
            }
            if seo.contains("seo") {
                s.push("fe-seo-geo-master".to_string());
            }
            append_audit_specialist_skills(&mut s, intent_lc);
            s.push("fe-code-quality-gate".to_string());
            s.push("fe-qa-responsive-emu".to_string());
        }
    }
    s
}

pub fn determine_agents(lane: &str, intent_lc: &str) -> Vec<String> {
    let needs_scout = is_showroom(intent_lc)
        || has(
            intent_lc,
            &[
                "video",
                "tiktok",
                "reels",
                "shorts",
                "scout",
                "reverse",
                "bóc tách",
                "tham khảo web",
                "học hỏi",
            ],
        );

    let is_takeover = has(
        intent_lc,
        &[
            "tiếp quản",
            "take over",
            "làm chủ",
            "khám bệnh",
            "đọc hiểu dự án",
        ],
    );

    let mut agents = match lane {
        "FE-DEPLOY" => vec![
            "fe_code_auditor".to_string(),
            "fe_devops_deployer".to_string(),
        ],
        "FE-AUDIT-QA" => {
            if has(
                intent_lc,
                &["ui", "ux", "ui/ux", "ux/ui", "slop", "thẩm mỹ", "design"],
            ) {
                vec![
                    "fe_ui_ux_critic".to_string(),
                    "fe_code_auditor".to_string(),
                    "fe_qa_tester".to_string(),
                ]
            } else {
                vec!["fe_code_auditor".to_string(), "fe_qa_tester".to_string()]
            }
        }
        "FE-MASTER-BUILD" => {
            if is_takeover {
                vec![
                    "fe_senior_dev".to_string(),
                    "fe_code_auditor".to_string(),
                    "fe_ui_ux_critic".to_string(),
                    "fe_qa_tester".to_string(),
                ]
            } else {
                let needs_design = has(
                    intent_lc,
                    &[
                        "mới",
                        "tạo",
                        "dựng",
                        "thiết kế",
                        "redesign",
                        "landing",
                        "ui",
                        "ux",
                        "ui/ux",
                        "ux/ui",
                        "giao diện",
                    ],
                );
                if needs_design {
                    vec![
                        "fe_ui_ux_critic".to_string(),
                        "fe_senior_dev".to_string(),
                        "fe_code_auditor".to_string(),
                        "fe_qa_tester".to_string(),
                    ]
                } else {
                    vec![
                        "fe_senior_dev".to_string(),
                        "fe_code_auditor".to_string(),
                        "fe_qa_tester".to_string(),
                    ]
                }
            }
        }
        _ => vec!["fe_senior_dev".to_string()],
    };

    if needs_scout && !agents.contains(&"fe_design_scout".to_string()) {
        agents.insert(0, "fe_design_scout".to_string());
    }
    agents
}

pub fn find_surgical_targets(root: &Path, prompt_lc: &str) -> Vec<SurgicalTarget> {
    let mut targets = Vec::new();
    let search_roots = [
        root.join("tool/dashboard"),
        root.join("src"),
        root.join("components"),
        root.join("app"),
        root.join("pages"),
    ];

    let stop_words: std::collections::HashSet<&str> = [
        "cho", "tôi", "làm", "sửa", "trang", "thêm", "của", "vào", "được", "không", "một", "các",
        "này", "với", "nhé", "luôn", "giúp", "muốn", "và", "tra", "biến", "trình", "bản", "hãy",
        "xem", "the", "for", "with", "from", "that", "this", "please", "make", "fix", "update",
        "change",
    ]
    .iter()
    .copied()
    .collect();

    let keywords: Vec<String> = prompt_lc
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3 && !stop_words.contains(*w))
        .take(10)
        .map(|s| s.to_string())
        .collect();

    if keywords.is_empty() {
        return targets;
    }

    for dir in &search_roots {
        if !dir.exists() {
            continue;
        }
        for entry in WalkDir::new(dir).max_depth(5).into_iter().flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let p = entry.path();
            let p_str = p.to_string_lossy().replace('\\', "/");
            if p_str.contains("node_modules")
                || p_str.contains("/.next")
                || p_str.contains("/dist/")
                || p_str.contains("/build/")
            {
                continue;
            }
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            if !matches!(
                ext,
                "tsx" | "ts" | "jsx" | "js" | "vue" | "svelte" | "astro"
            ) {
                continue;
            }

            let rel = p
                .strip_prefix(root)
                .unwrap_or(p)
                .to_string_lossy()
                .replace('\\', "/");
            let file_name = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();

            if is_safe_rel_path(&rel) && keywords.iter().any(|kw| file_name.contains(kw)) {
                targets.push(SurgicalTarget {
                    file: rel,
                    range: "1:60",
                });
            }

            if targets.len() >= 4 {
                return targets;
            }
        }
    }
    targets
}

pub fn determine_solution_archetype(
    lane: &str,
    genre: &str,
    intent_lc: &str,
) -> Option<&'static str> {
    if has(
        intent_lc,
        &[
            "tiếp quản",
            "take over",
            "làm chủ",
            "khám bệnh",
            "đọc hiểu dự án",
        ],
    ) {
        return Some("Takeover Audit: AST deps, <=250 LOC co-location, sloplint");
    }
    if genre == "interactive-3d-showroom-clone" {
        return Some(
            "3D Showroom Clone: Ego Lite TaskSpace, CardSwap/Wheel engine.ts, <=200 LOC JSX",
        );
    }
    if has(intent_lc, &["filter", "tìm kiếm", "sort"]) {
        return Some("Two-Tier State: URL searchParams + Suspense");
    }
    if has(intent_lc, &["dialog", "modal", "popup"]) {
        return Some("Accessible Dialog: focus trap, Escape, EnterOnce");
    }
    if has(intent_lc, &["card", "danh sách"]) {
        return Some("Framed-Sheet: flat-at-rest, concentric radius");
    }
    if has(intent_lc, &["expand", "accordion", "chi tiết"]) {
        return Some("CSS Grid Reveal: 0fr -> 1fr GPU transition");
    }
    if has(intent_lc, &["checkout", "thanh toán", "payos", "stripe"]) {
        return Some("Checkout: Server Action + Optimistic UI + Idempotency Key");
    }
    if lane == "FE-THUNDER" || lane == "FE-DEPLOY" || lane == "FE-AUDIT-QA" {
        return None;
    }
    Some("ViciEO Signature UI: Flat-at-Rest, <3% Brand Accent, 4px Grid")
}

fn check_and_update_agy_dedupe(root: &Path, conv_id: &str, prompt: &str) -> bool {
    let state_dir = root.join("ai/state");
    let _ = fs::create_dir_all(&state_dir);
    let state_file = state_dir.join("format-reminder-state.json");

    let mut hasher = Sha256::new();
    hasher.update(format!("{conv_id}|{prompt}").as_bytes());
    let key = format!("{:x}", hasher.finalize());
    let bucket = if conv_id.is_empty() {
        "default"
    } else {
        conv_id
    };

    let mut convs: Map<String, Value> = fs::read_to_string(&state_file)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|v| v.get("conversations").and_then(|c| c.as_object()).cloned())
        .unwrap_or_default();

    if convs.get(bucket).and_then(|v| v.as_str()) == Some(&key) {
        return true;
    }

    if convs.len() >= 64 && !convs.contains_key(bucket) {
        if let Some(oldest) = convs.keys().next().cloned() {
            convs.remove(&oldest);
        }
    }
    convs.insert(bucket.to_string(), Value::String(key));
    let _ = fs::write(
        &state_file,
        serde_json::to_string(&json!({ "conversations": convs })).unwrap_or_default(),
    );
    false
}

pub fn run_route(args: &[String]) -> i32 {
    let root = detect_workspace_root();
    let is_agy = args.iter().any(|a| a == "--agy");
    let mut prompt = String::new();
    let mut conv_id = String::new();
    let mut task_id = args
        .iter()
        .position(|a| a == "--task-id")
        .and_then(|pos| args.get(pos + 1))
        .cloned();

    if let Some(pos) = args.iter().position(|a| a == "--prompt") {
        if let Some(val) = args.get(pos + 1) {
            prompt = val.clone();
        }
    } else {
        let mut stdin_raw = String::new();
        let _ = io::stdin().read_to_string(&mut stdin_raw);
        if !stdin_raw.trim().is_empty() {
            if let Ok(v) = serde_json::from_str::<Value>(&stdin_raw) {
                prompt = v
                    .get("prompt")
                    .or_else(|| v.get("lastUserInput"))
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string();
                conv_id = v
                    .get("conversationId")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string();
                if task_id.is_none() {
                    task_id = v
                        .get("task_id")
                        .and_then(|x| x.as_str())
                        .map(|s| s.to_string());
                }
            } else {
                prompt = stdin_raw;
            }
        }
    }

    if is_agy && check_and_update_agy_dedupe(&root, &conv_id, &prompt) {
        println!("{{}}");
        return 0;
    }

    let prompt_lc = prompt.to_lowercase();
    let intent_lc = intent_text(&prompt_lc);
    let lane = classify_lane(&intent_lc);
    let stack = detect_stack(&root, &intent_lc);
    let (genre, seo) = classify_genre(&intent_lc);
    let reuse = find_reusable_candidates(&root, &intent_lc);
    let skills = select_skills(lane, genre, seo, &intent_lc);
    let browser = crate::devops_sync::detect_preferred_browser();
    let agents = determine_agents(lane, &intent_lc);
    let surgical_files = find_surgical_targets(&root, &prompt_lc);
    let solution_archetype = determine_solution_archetype(lane, genre, &intent_lc);

    let packet = RoutePacket {
        lane: lane.to_string(),
        stack,
        genre: genre.to_string(),
        seo: seo.to_string(),
        browser,
        task_id,
        agents,
        skills,
        surgical_files,
        solution_archetype,
        reuse,
    };

    let packet_json = serde_json::to_string(&packet).unwrap_or_else(|_| "{}".to_string());
    if let Some(tid) = packet.task_id.as_deref() {
        if !crate::bus_verdict::valid_task_id(tid) {
            eprintln!("Invalid task ID");
            return 2;
        }
        let routes = root.join("ai/state/routes");
        let saved = fs::create_dir_all(&routes).and_then(|_| {
            if routes.canonicalize()? != root.canonicalize()?.join("ai/state/routes") {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "route directory escapes workspace",
                ));
            }
            crate::bus_verdict::write_atomic(
                &routes.join(format!("{tid}.json")),
                packet_json.as_bytes(),
            )
        });
        if let Err(e) = saved {
            eprintln!("Cannot save route plan: {e}");
            return 1;
        }
    }
    let primary_agent = packet
        .agents
        .first()
        .map(|s| s.as_str())
        .unwrap_or("fe_senior_dev");

    let directive = if lane == "FE-THUNDER" {
        format!(
            "@fe:ctx{packet_json}\n🏷️ [Elegans :: {primary_agent}]\n> ⚡ [FE-THUNDER] Xưng `Ngài Vmax` / `con`. Trả lời thẳng, không gọi cổng nặng."
        )
    } else {
        format!(
            "@fe:ctx{packet_json}\n🏷️ [Elegans :: {primary_agent}]\n> 🎯 [{lane} · {}] Xưng `Ngài Vmax` / `con`. Đọc skill trong `skills[]`, truyền data qua `fe-core bus`.",
            packet.stack
        )
    };

    if is_agy {
        let out = json!({
            "injectSteps": [
                {
                    "systemMessage": {"systemMessage": format!("@fe:ctx{}", json!({"lane":packet.lane,"agents":packet.agents,"skills":packet.skills}))}
                }
            ]
        });
        println!("{}", out);
    } else {
        println!("{}", directive);
    }
    0
}
