//! 파이프라인 진입 판정. 위키를 다루는 명령은 실행 전에 "마지막 동기화가 성공했고 그 뒤 원격에 새 커밋이 없는지"를 본다.
//! 아니면 종료 코드 6과 `NEXT=sync|wait|report` 한 줄로 멈춘다. 세션 시작 훅은 `gate --session`으로 동기화를 돌리고 결과를 훅 JSON으로 낸다.
use crate::wiki;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const HELP: &str = "yw-wiki gate [위키 경로] [--session]
위키 명령(search · registry · inventory · scan · review · fix)은 이 판정을 먼저 지난다.
통과: 마지막 sync가 0으로 끝났고, 그 뒤 원격 main에 새 커밋이 없다(원격 확인은 10분 재사용, 원격을 못 읽으면 12시간 안의 sync만 인정).
      원격이 앞섰어도 그 커밋이 모두 이 PC에 있으면(이 PC가 push한 것뿐) 통과하고 기록을 새 원격으로 고친다.
멈춤: 종료 코드 6과 한 줄 — NEXT=sync(yw-wiki sync 뒤 다시) · NEXT=wait(세션 시작 동기화가 끝나면 다시) · NEXT=report(사람에게 알리고 멈춤).
--session: 세션 시작 훅용. 이미 최신이면 sync를 건너뛰고, 아니면 sync를 돌린 뒤 결과를 훅 JSON(systemMessage · additionalContext)으로 낸다. 언제나 종료 코드 0.";

pub const STOP: i32 = 6;
const FRESH_SECS: u64 = 600;
const MAX_AGE_SECS: u64 = 12 * 3600;

fn state_dir(root: &Path) -> PathBuf {
    root.join(".yw-wiki")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn read_json(p: &Path) -> serde_json::Value {
    serde_json::from_str(&wiki::read(p)).unwrap_or(serde_json::Value::Null)
}

fn write_json(p: &Path, v: &serde_json::Value) {
    let _ = std::fs::create_dir_all(p.parent().unwrap());
    let _ = std::fs::write(p, serde_json::to_string_pretty(v).unwrap_or_default());
}

/// 원격 main의 최신 커밋. 원격이 없거나 못 읽으면 None
fn remote_head(root: &Path) -> Option<String> {
    if wiki::out(&wiki::git(root, &["remote"])).trim().is_empty() {
        return None;
    }
    if std::env::var_os("YW_NO_NETWORK").is_some() {
        return None;
    }
    let o = wiki::git(root, &["ls-remote", "origin", "refs/heads/main"]);
    if !o.status.success() {
        return None;
    }
    wiki::out(&o).split_whitespace().next().map(String::from)
}

/// sync가 끝날 때 기록한다: 시각 · 종료 코드 · 받은 원격 main 커밋
pub fn record_sync(root: &Path, code: i32) {
    let origin = wiki::out(&wiki::git(root, &["rev-parse", "--verify", "-q", "origin/main"])).trim().to_string();
    write_json(&state_dir(root).join("last-sync.json"), &json!({"at": now(), "code": code, "origin": origin}));
    write_json(&state_dir(root).join("last-fresh.json"), &json!({"at": now(), "origin": origin}));
}

/// 세션 시작 동기화가 도는 중인가(잠금 파일의 프로세스가 살아 있을 때만)
pub fn session_running(root: &Path) -> bool {
    let lock = state_dir(root).join("session-sync.lock");
    let Ok(pid) = wiki::read(&lock).trim().parse::<u32>() else { return false };
    #[cfg(unix)]
    {
        std::process::Command::new("kill").args(["-0", &pid.to_string()]).stderr(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        false
    }
}

/// 동기화 뒤 원격이 움직인 것이 이 PC의 push뿐인가: 동기화한 원격 커밋에서 이어지고, 원격 커밋이 지금 HEAD에 들어 있다.
/// 원격 커밋을 이 PC가 모르면(다른 기기가 push) 아니다
fn own_push(root: &Path, synced: &str, head: &str) -> bool {
    let anc = |a: &str, b: &str| wiki::git(root, &["merge-base", "--is-ancestor", a, b]).status.success();
    !synced.is_empty() && anc(synced, head) && anc(head, "HEAD")
}

/// 판정. Ok면 통과, Err((next, 이유))면 멈춤
pub fn check(root: &Path) -> Result<(), (&'static str, String)> {
    if std::env::var_os("YW_NO_GATE").is_some() {
        return Ok(());
    }
    if !root.join(".git").exists() {
        return Ok(()); // git이 아닌 위키(시험용)는 판정하지 않는다
    }
    if session_running(root) {
        return Err(("wait", "세션 시작 동기화가 진행 중입니다".into()));
    }
    let branch = wiki::out(&wiki::git(root, &["branch", "--show-current"])).trim().to_string();
    if branch != "main" {
        return Err(("report", format!("지금 브랜치가 main이 아닙니다({branch}). 위키 작업은 main에서만 합니다")));
    }
    let last = read_json(&state_dir(root).join("last-sync.json"));
    let Some(at) = last["at"].as_u64() else {
        return Err(("sync", "이 PC에서 아직 동기화한 기록이 없습니다".into()));
    };
    if last["code"].as_i64() != Some(0) {
        return Err(("sync", format!("마지막 동기화가 끝나지 않았습니다(종료 코드 {})", last["code"])));
    }
    let fresh = read_json(&state_dir(root).join("last-fresh.json"));
    let synced_origin = last["origin"].as_str().unwrap_or("").to_string();
    if fresh["at"].as_u64().map(|t| now().saturating_sub(t) <= FRESH_SECS).unwrap_or(false) && fresh["origin"].as_str() == Some(synced_origin.as_str()) {
        return Ok(());
    }
    match remote_head(root) {
        Some(head) if head == synced_origin => {
            write_json(&state_dir(root).join("last-fresh.json"), &json!({"at": now(), "origin": head}));
            Ok(())
        }
        // 원격이 앞선 커밋이 모두 이 PC에 있으면(내가 push한 것뿐) 받을 것이 없다. 기록을 새 원격으로 고쳐 통과한다
        Some(head) if own_push(root, &synced_origin, &head) => {
            write_json(&state_dir(root).join("last-sync.json"), &json!({"at": at, "code": 0, "origin": head}));
            write_json(&state_dir(root).join("last-fresh.json"), &json!({"at": now(), "origin": head}));
            Ok(())
        }
        Some(_) => Err(("sync", "마지막 동기화 뒤 원격 main에 새 커밋이 있습니다".into())),
        None if now().saturating_sub(at) <= MAX_AGE_SECS => Ok(()),
        None => Err(("sync", "원격을 읽지 못했고 마지막 동기화가 12시간을 넘었습니다".into())),
    }
}

/// 위키 명령 앞에서 부른다. 멈추면 NEXT= 줄을 찍고 종료 코드를 돌려준다
pub fn enforce(root: &Path) -> Option<i32> {
    match check(root) {
        Ok(()) => None,
        Err((next, why)) => {
            println!("멈춤: {why}");
            println!("NEXT={next}");
            Some(STOP)
        }
    }
}

fn session(root: &Path) -> i32 {
    let name = wiki::tstr(&wiki::config(root), &["wiki", "name"]).unwrap_or_else(|| wiki::name(root));
    let (msg, ctx) = if check(root).is_ok() {
        (format!("[{name}] 이미 최신이에요(yw-wiki {}).", crate::VERSION), "세션 시작 확인: 이미 최신. 파이프라인에 들어갈 수 있다.".to_string())
    } else {
        let lock = state_dir(root).join("session-sync.lock");
        let _ = std::fs::create_dir_all(state_dir(root));
        let _ = std::fs::write(&lock, std::process::id().to_string());
        let (lines, code) = crate::sync::run(root);
        let _ = std::fs::remove_file(&lock);
        let head = lines.first().cloned().unwrap_or_default();
        let markers: Vec<String> = lines.iter().filter(|l| l.starts_with("NEXT=") || l.starts_with("ASK_NOW=")).cloned().collect();
        (
            if head.starts_with('[') { head } else { format!("[{name}] {head}") },
            format!("세션 시작 동기화가 끝났다(종료 코드 {code}). {}", if markers.is_empty() { String::new() } else { format!("표식 줄: {}", markers.join(" ")) }),
        )
    };
    println!("{}", json!({"systemMessage": msg, "hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": format!("[파이프라인 gate] {ctx}")}}));
    0
}

pub fn main(args: &[String]) -> i32 {
    let (root, rest) = wiki::root_and_rest(args);
    if rest.iter().any(|a| a == "--session") {
        return session(&root);
    }
    match check(&root) {
        Ok(()) => {
            println!("통과");
            0
        }
        Err((next, why)) => {
            println!("멈춤: {why}");
            println!("NEXT={next}");
            STOP
        }
    }
}
