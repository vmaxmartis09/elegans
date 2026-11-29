use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const DEFAULT_REPO: &str = "https://github.com/vmaxmartis09/elegans.git";
static TMP_ID: AtomicU64 = AtomicU64::new(0);

struct TempCheckout {
    path: PathBuf,
}

impl TempCheckout {
    fn new() -> Result<Self, String> {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        for _ in 0..32 {
            let id = TMP_ID.fetch_add(1, Ordering::Relaxed);
            let dir =
                std::env::temp_dir().join(format!("elegans-update-{}-{id}", std::process::id()));
            match builder.create(&dir) {
                Ok(()) => return Ok(Self { path: dir }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("cannot create temp dir: {e}")),
            }
        }
        Err("cannot reserve a temporary update directory".to_owned())
    }
}

impl Drop for TempCheckout {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn is_full_sha(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn resolve_remote_main_sha(repo: &str) -> Result<String, String> {
    let out = Command::new("git")
        .args(["ls-remote", repo, "refs/heads/main"])
        .output()
        .map_err(|e| format!("git ls-remote failed: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git ls-remote failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let sha = stdout
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_lowercase();
    if !is_full_sha(&sha) {
        return Err(format!("invalid remote SHA from git ls-remote: '{sha}'"));
    }
    Ok(sha)
}

fn run_git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(|e| format!("git {} failed: {e}", args.join(" ")))?;
    if !out.status.success() {
        return Err(format!(
            "git {} exited with {}: {}",
            args.join(" "),
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn fetch_verified_checkout(
    repo: &str,
    commit: Option<&str>,
    dest: &Path,
) -> Result<String, String> {
    let target_sha = match commit {
        Some(c) => {
            let norm = c.trim().to_lowercase();
            if !is_full_sha(&norm) {
                return Err(format!(
                    "--commit must be a 40-character hexadecimal Git SHA (got '{c}')"
                ));
            }
            norm
        }
        None => resolve_remote_main_sha(repo)?,
    };

    run_git(dest, &["init", "-q"])?;
    run_git(dest, &["remote", "add", "origin", repo])?;
    run_git(dest, &["fetch", "--depth", "1", "origin", &target_sha])?;
    run_git(dest, &["checkout", "--detach", "-q", "FETCH_HEAD"])?;

    let actual_sha = run_git(dest, &["rev-parse", "HEAD"])?.to_lowercase();
    if actual_sha != target_sha {
        return Err(format!(
            "checkout SHA mismatch: expected {target_sha}, got {actual_sha}"
        ));
    }
    Ok(actual_sha)
}

fn invoke_installer(checkout: &Path, target_root: &Path) -> Result<(), String> {
    let status = if cfg!(windows) {
        let script = checkout.join("install.ps1");
        Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&script)
            .arg("-TargetDir")
            .arg(target_root)
            .status()
            .map_err(|e| format!("failed to run install.ps1: {e}"))?
    } else {
        let script = checkout.join("install.sh");
        Command::new("bash")
            .arg(&script)
            .arg(target_root)
            .status()
            .map_err(|e| format!("failed to run install.sh: {e}"))?
    };

    if !status.success() {
        return Err(format!("installer exited with {status}"));
    }
    Ok(())
}

pub fn run_update(args: &[String]) -> i32 {
    let commit = match args.iter().position(|a| a == "--commit") {
        Some(i) => match args.get(i + 1) {
            Some(v) => Some(v.as_str()),
            None => {
                eprintln!("@fe:update_err{{\"msg\":\"--commit requires a 40-char SHA\"}}");
                return 1;
            }
        },
        None => None,
    };

    let root = crate::router::detect_workspace_root();
    let repo = std::env::var("ELEGANS_UPDATE_REPO").unwrap_or_else(|_| DEFAULT_REPO.to_string());
    let tmp = match TempCheckout::new() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("@fe:update_err{{\"msg\":\"{e}\"}}");
            return 1;
        }
    };

    let sha = match fetch_verified_checkout(&repo, commit, &tmp.path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("@fe:update_err{{\"msg\":\"{e}\"}}");
            return 1;
        }
    };

    if let Err(e) = invoke_installer(&tmp.path, &root) {
        eprintln!("@fe:update_err{{\"msg\":\"{e}\"}}");
        return 1;
    }

    println!(
        "@fe:update{}",
        json!({ "ok": true, "commit": sha, "target": root.display().to_string() })
    );
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fetches_current_or_pinned_commit_from_local_repo() {
        let base = TempCheckout::new().unwrap();
        let origin = base.path.join("origin");
        let work = base.path.join("work");
        let dest = base.path.join("dest");
        fs::create_dir_all(&origin).unwrap();
        fs::create_dir_all(&work).unwrap();
        fs::create_dir_all(&dest).unwrap();

        run_git(&origin, &["init", "--bare", "-b", "main"]).unwrap();
        run_git(&work, &["init", "-b", "main"]).unwrap();
        run_git(&work, &["config", "user.email", "test@example.com"]).unwrap();
        run_git(&work, &["config", "user.name", "Tester"]).unwrap();

        fs::write(work.join("README.md"), "v1\n").unwrap();
        run_git(&work, &["add", "."]).unwrap();
        run_git(&work, &["commit", "-m", "v1"]).unwrap();
        let sha1 = run_git(&work, &["rev-parse", "HEAD"]).unwrap();

        fs::write(work.join("README.md"), "v2\n").unwrap();
        run_git(&work, &["add", "."]).unwrap();
        run_git(&work, &["commit", "-m", "v2"]).unwrap();
        let sha2 = run_git(&work, &["rev-parse", "HEAD"]).unwrap();

        let origin_url = format!("file://{}", origin.display());
        run_git(&work, &["remote", "add", "origin", &origin_url]).unwrap();
        run_git(&work, &["push", "origin", "main"]).unwrap();

        // Pinned older commit works
        let got1 = fetch_verified_checkout(&origin_url, Some(&sha1), &dest).unwrap();
        assert_eq!(got1, sha1);
        assert_eq!(
            fs::read_to_string(dest.join("README.md"))
                .unwrap()
                .lines()
                .collect::<Vec<_>>(),
            ["v1"]
        );

        // Latest main works
        let dest2 = base.path.join("dest2");
        fs::create_dir_all(&dest2).unwrap();
        let got2 = fetch_verified_checkout(&origin_url, None, &dest2).unwrap();
        assert_eq!(got2, sha2);
        assert_eq!(
            fs::read_to_string(dest2.join("README.md"))
                .unwrap()
                .lines()
                .collect::<Vec<_>>(),
            ["v2"]
        );

        // Short/invalid SHA rejected
        assert!(fetch_verified_checkout(&origin_url, Some("abc123"), &dest2).is_err());
    }
}
