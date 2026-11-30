//! 도구 하네스. Claude Code · Codex의 도구 호출 전후 · 서브에이전트 시작 · 끝에 같은 규칙으로 판정한다(AGENTS.md "도구 하네스").
//! 막을 때만 훅 JSON을 내고(`[하네스]`로 시작하는 이유), 판정할 수 없으면 막지 않는다. 언제나 종료 코드 0.
use crate::wiki;
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};

pub const HELP: &str = "yw-wiki hook --tool claude|codex   (훅 JSON을 표준 입력으로 받는다)
도구 호출 전(PreToolUse)에 막는 것:
  쓰기: 원본(0.RAW)의 있는 파일 고치기 · 세팅 관리 파일(_templates · tools · .claude · .githooks · AGENTS.md · README.md · .wiki-setting.toml) ·
        목차(index.md, yw-wiki index로) · 작업 기록(log.md, yw-wiki log로) · 조사 기록(inventory.json, scan merge로) · 서브에이전트의 결과 폴더 밖 쓰기
  셸: git reset --hard · stash · push --force · branch -D · clean -f · checkout --force · restore, 원본 지우기, 위 쓰기 대상으로의 리디렉션
  에이전트: 범용 에이전트 · 모델 지정 · 한 번에 6개 넘게 · 같은 종류 판단 · 찾기 에이전트 둘 · 메인이 최상위 모델일 때 wiki-analyst
  읽기: 스킬을 시작하기 전 메인 세션의 위키(2.LLM_WIKI) 읽기 · 200줄 넘는 위키 페이지 통째로 읽기
도구 호출 뒤(PostToolUse): 출력의 표식 줄(NEXT= · ASK_NOW=)을 찾아 그때 지킬 규칙을 additionalContext로 준다.
서브에이전트 끝(SubagentStop): 읽기 에이전트의 1500자 넘는 대화 답은 한 번 되돌려 결과 파일로 쓰게 한다.";

const READERS: &[&str] = &["source-searcher", "connector-searcher"];
const AGENTS: &[&str] = &["source-searcher", "connector-searcher", "wiki-finder", "wiki-analyst"];
const MAX_AGENTS: usize = 6;

struct Call {
    event: String,
    tool: String,
    input: Value,
    agent_id: String,
    session: String,
    transcript: String,
    raw: Value,
}

fn state_path(root: &Path, session: &str) -> PathBuf {
    let safe: String = session.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    root.join(".yw-wiki").join("hooks").join(format!("{}.json", if safe.is_empty() { "default" } else { &safe }))
}

fn load_state(root: &Path, session: &str) -> Value {
    let v: Value = serde_json::from_str(&wiki::read(&state_path(root, session))).unwrap_or(Value::Null);
    if v.is_object() { v } else { json!({"running": [], "skills": [], "told": []}) }
}

fn save_state(root: &Path, session: &str, v: &Value) {
    let p = state_path(root, session);
    let _ = std::fs::create_dir_all(p.parent().unwrap());
    let _ = std::fs::write(p, v.to_string());
}

fn deny(c: &Call, why: &str) {
    let reason = format!("[하네스] {why}");
    if c.event == "PreToolUse" {
        println!("{}", json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": reason}}));
    } else {
        println!("{}", json!({"decision": "block", "reason": reason}));
    }
}

/// 위키 루트 기준 상대 경로(루트 밖이면 None)
fn rel_of(root: &Path, p: &str, cwd: &Path) -> Option<String> {
    let p = bash_path(p);
    let p = p.as_str();
    let path = if p.starts_with('~') { wiki::expand(p) } else if Path::new(p).is_absolute() { PathBuf::from(p) } else { cwd.join(p) };
    let norm = |x: &Path| -> PathBuf {
        let mut out = PathBuf::new();
        for c in x.components() {
            match c {
                std::path::Component::ParentDir => {
                    out.pop();
                }
                std::path::Component::CurDir => {}
                o => out.push(o.as_os_str()),
            }
        }
        out
    };
    let root = std::fs::canonicalize(root).unwrap_or(root.to_path_buf());
    let path = norm(&path);
    // 있으면 바로가기까지 끝까지 풀고, 없으면(새 파일) 부모 폴더까지 푼다
    let path = std::fs::canonicalize(&path)
        .ok()
        .or_else(|| path.parent().and_then(|d| std::fs::canonicalize(d).ok()).map(|d| d.join(path.file_name().unwrap_or_default())))
        .unwrap_or(path);
    path.strip_prefix(&root).ok().map(|r| r.to_string_lossy().replace('\\', "/"))
}

/// 쓰기 대상 판정. 막을 이유(없으면 None)
fn write_rule(root: &Path, rel: &str, subagent: bool) -> Option<String> {
    // 대소문자를 바꾼 경로(macOS 등 대소문자 무시 파일 시스템)도 같은 대상으로 본다
    let lower = rel.to_lowercase();
    let rel = lower.as_str();
    let raw = format!("{}/", wiki::RAW.to_lowercase());
    if rel.starts_with(".git/") || rel == ".git" {
        return Some("git 내부(.git/)는 git 명령으로만 바꿉니다(설정 · 훅 파일을 직접 쓰지 않습니다)".into());
    }
    if rel.starts_with(".yw-wiki/") || rel == ".yw-wiki" {
        return Some("하네스 상태(.yw-wiki/)는 CLI만 씁니다".into());
    }
    if rel.starts_with(&raw) && root.join(rel).exists() || (rel.starts_with(&raw) && wiki::walk(&root.join(wiki::RAW)).iter().any(|p| p.strip_prefix(root).map(|r| r.to_string_lossy().replace('\\', "/").to_lowercase() == rel).unwrap_or(false))) {
        return Some("원본(0.RAW)의 있는 파일은 사람만 고칩니다. LLM은 읽기만 합니다(다시 열 수 없는 대화를 남길 때만 새 파일)".into());
    }
    let managed = ["_templates/", "tools/", ".claude/", ".githooks/", ".codex/"];
    if managed.iter().any(|m| rel.starts_with(m)) || ["agents.md", "claude.md", "readme.md", ".wiki-setting.toml", "설명서.md", "아키텍처.md"].contains(&rel) {
        return Some("세팅 관리 파일은 위키에서 고치지 않습니다. 세팅 프로젝트(yw-wiki-setting) main에서 고친 뒤 yw-wiki setting upgrade로 받습니다".into());
    }
    if rel == format!("{}/index.md", wiki::WIKI.to_lowercase()) {
        return Some("목차는 yw-wiki index가 만듭니다. 손으로 쓰지 않습니다".into());
    }
    if rel == format!("{}/log.md", wiki::WIKI.to_lowercase()) {
        return Some("작업 기록은 yw-wiki log로만 더합니다(추가만)".into());
    }
    if rel.starts_with(&format!("{}/", wiki::CHANGES.to_lowercase())) && rel.ends_with("/inventory.json") {
        return Some("조사 기록(inventory.json)은 yw-wiki scan merge가 만듭니다".into());
    }
    if subagent {
        let ok = rel.starts_with(&format!("{}/", wiki::CHANGES.to_lowercase())) && rel.contains("/scan/") && !rel.ends_with("select.json") && !rel.ends_with("estimate.json") && !rel.ends_with("usage.jsonl") && !rel.ends_with(".seen.json");
        if !ok {
            return Some("서브에이전트는 결과 파일(1.WIKI_CHANGES/<batch>/scan/<원천 id>.json)에만 씁니다. 위키 반영은 메인이 합니다".into());
        }
    }
    None
}

fn shell_rules(root: &Path, cmd: &str, cwd: &Path, subagent: bool) -> Option<String> {
    let c = cmd.replace(['\n', '\t'], " ");
    let danger: &[(&str, &str)] = &[
        (r"\bgit\b[^;&|]*\breset\b[^;&|]*--hard", "git reset --hard"),
        (r"\bgit\b[^;&|]*\bstash\b", "git stash"),
        (r"\bgit\b[^;&|]*\bpush\b[^;&|]*(--force|\s-f\b|--force-with-lease|\s\+)", "강제 push"),
        (r"\bgit\b[^;&|]*\bbranch\b[^;&|]*\s-D\b", "git branch -D"),
        (r"\bgit\b[^;&|]*\bclean\b[^;&|]*-[a-zA-Z]*f", "git clean -f"),
        (r"\bgit\b[^;&|]*\bcheckout\b[^;&|]*(--force|\s-f\b|\s--\s|\s\.(\s|$))", "강제 checkout"),
        (r"\bgit\b[^;&|]*\brestore\b", "git restore"),
        (r"\bgit\b[^;&|]*-c\s+(core\.hooksPath|alias\.)", "git -c core.hooksPath · alias"),
        (r"--no-verify", "커밋 전 점검 건너뛰기(--no-verify)"),
    ];
    for (pat, name) in danger {
        if fancy_regex::Regex::new(pat).ok()?.is_match(&c).unwrap_or(false) {
            return Some(format!("{name}는 작업을 버리거나 되돌리기 어려워 쓰지 않습니다. 멈춘 저장소는 yw-wiki sync 안내대로 정리하고, 필요하면 사람에게 알립니다"));
        }
    }
    if subagent && fancy_regex::Regex::new(r"\byw-wiki\s+(sync|upgrade|setting|scan\s+(merge|record|usage|select))\b").ok()?.is_match(&c).unwrap_or(false) {
        return Some("서브에이전트는 동기화 · 세팅 · 메인 전용 조사 단계를 실행하지 않습니다. NEXT= 줄이나 오류를 첫 줄에 그대로 보고하고 멈춥니다".into());
    }
    // 보호 경로를 건드리는 셸 명령: 읽기 전용 명령이 아니면 막는다(리디렉션 · cp · sed -i · tee · install · rm …)
    segment_rules(root, cmd, cwd, subagent, 0)
}

/// 읽기만 하는 명령(보호 경로를 인자로 받아도 통과). 리디렉션 대상이면 이 목록이어도 막는다
const READONLY: &[&str] = &["cat", "less", "more", "head", "tail", "grep", "egrep", "rg", "wc", "ls", "file", "stat", "diff", "cmp", "yw-wiki", "echo", "printf", "test", "[", "md5", "shasum", "sha256sum", "awk", "sed", "jq", "sort", "uniq", "cut", "tr", "column", "open", "code"];
/// 앞에 붙는 감싸기 명령(벗기고 진짜 명령을 본다)
const WRAPPERS: &[&str] = &["sudo", "env", "nohup", "command", "time", "nice", "exec", "xargs", "builtin", "stdbuf", "timeout"];
/// 지우는 명령: 원본(0.RAW) 경로를 받으면 늘 막는다
const DELETERS: &[&str] = &["rm", "rmdir", "unlink", "mv", "trash", "shred", "truncate"];

fn segment_rules(root: &Path, cmd: &str, cwd: &Path, subagent: bool, depth: usize) -> Option<String> {
    if depth > 3 {
        return Some("셸 명령이 너무 깊게 감싸져 있어 판정할 수 없습니다. 감싸지 않고 실행합니다".into());
    }
    // 명령 치환 · 프로세스 치환($( ) · 백틱 · <( ) · >( )) 안쪽도 같은 규칙으로
    for pat in [r"\$\(([^()]*)\)", r"`([^`]*)`", r"[<>]\(([^()]*)\)"] {
        for cap in fancy_regex::Regex::new(pat).ok()?.captures_iter(cmd).flatten() {
            if let Some(inner) = cap.get(1) {
                if let Some(why) = segment_rules(root, inner.as_str(), cwd, subagent, depth + 1) {
                    return Some(why);
                }
            }
        }
    }
    // ; && || | 줄바꿈으로 조각을 나눈다. 따옴표 밖에서만 나누되, 셸과 어긋날 수 있으면($'…' · 닫히지 않은 따옴표 · shlex 실패)
    // 따옴표 안까지 모두 나눈다(더 많이 막는 쪽). 기준 폴더는 확실한 cd(있는 폴더를 글자 그대로, 뒤가 &&)만 바꾸고,
    // 그 밖의 cd(실패할 수 있음 · cd - · 변수 · 파이프 안)는 원래 폴더도 함께 본다
    let segs = split_segments(cmd);
    let mut bases: Vec<PathBuf> = vec![cwd.to_path_buf()];
    let mut visited: Vec<PathBuf> = vec![cwd.to_path_buf()]; // cd - · popd는 거친 어느 폴더로든 돌아갈 수 있다
    let mut unknown_cwd = false; // 풀 수 없는 cd(변수 · 명령 치환 · 글롭) 뒤: 기준 폴더를 모른다
    let mut prev_sep = String::new();
    for (seg, sep) in segs {
        let before = std::mem::replace(&mut prev_sep, sep.clone());
        let seg = seg.as_str();
        let words = shlex::split(seg).unwrap_or_else(|| seg.split_whitespace().map(String::from).collect());
        let mut i = 0;
        // 앞의 환경 변수 대입 · 감싸기 벗기기
        while i < words.len() && (words[i].contains('=') && !words[i].starts_with('-') && !words[i].starts_with('>') || WRAPPERS.contains(&base(&words[i]).as_str()) || (i > 0 && WRAPPERS.contains(&base(&words[i - 1]).as_str()) && words[i].starts_with('-'))) {
            i += 1;
        }
        let Some(argv0) = words.get(i).map(|w| base(w)) else { continue };
        let args = &words[i + 1..];
        if ["cd", "pushd", "popd", "chdir"].contains(&argv0.as_str()) {
            // 옵션(-P · -L · --)은 빼고 대상을 본다. - · +N · popd는 거친 폴더 중 하나로 돌아간다
            let plain: Vec<&String> = args.iter().filter(|a| !a.starts_with('-') && !a.starts_with('+')).collect();
            let unresolvable = plain.iter().any(|a| a.chars().any(|c| "$`*?[]{}\\".contains(c)) || (a.starts_with('~') && !a.starts_with("~/") && a.as_str() != "~"));
            if unresolvable {
                unknown_cwd = true;
                continue;
            }
            let resolve = |b: &Path, to: &str| -> PathBuf { let to = &bash_path(to); if to.starts_with('~') { wiki::expand(to) } else if Path::new(to).is_absolute() { PathBuf::from(to) } else { b.join(to) } };
            let to = plain.first().map(|s| s.as_str()).unwrap_or(if argv0 == "cd" && args.is_empty() { "~" } else { "" });
            let targets: Vec<PathBuf> = if to.is_empty() { vec![] } else { bases.iter().map(|b| resolve(b, to)).filter(|t| t.is_dir()).collect() };
            // 확실한 이동: 앞이 처음 · && · ; · 줄바꿈(|| · | 뒤면 cd가 건너뛰어질 수 있다), 뒤가 &&, cd <폴더> 하나
            let prev_ok = ["", "&&", ";", "\n"].contains(&before.as_str());
            let literal = argv0 == "cd" && plain.len() == 1 && !args.iter().any(|a| a == "-") && prev_ok;
            for t in &targets {
                if !visited.contains(t) {
                    visited.push(t.clone());
                }
            }
            if literal && sep == "&&" && !targets.is_empty() && targets.len() == bases.len() {
                bases = targets; // 확실히 옮겨 간다(실패하면 && 뒤는 돌지 않는다)
            } else {
                // 옮겨 갔을 수도, 실패했을 수도, 이전 폴더로 돌아갔을 수도 있다: 거친 폴더를 모두 본다
                for t in visited.iter() {
                    if !bases.contains(t) {
                        bases.push(t.clone());
                    }
                }
            }
            continue;
        }
        if unknown_cwd {
            // 기준 폴더를 모르면 쓰기 여부를 인자로 가릴 수 없다: 읽기 전용 명령만 통과(sed · awk · perl · find · 셸 · eval은 쓸 수 있어 제외)
            let read_only_here = READONLY.contains(&argv0.as_str()) && !["sed", "awk", "perl", "find", "xargs"].contains(&argv0.as_str())
                || argv0 == "git" && ["log", "show", "diff", "status", "blame", "ls-files", "grep", "rev-parse", "rev-list", "merge-base", "cat-file"].contains(&git_sub(args));
            // 리디렉션 대상이 정확히 /dev/null일 때만 예외(>f 붙임꼴 또는 > 다음 낱말)
            let redirect = args.iter().enumerate().any(|(k, a)| {
                let head = a.trim_start_matches(|c: char| c.is_ascii_digit() || c == '&');
                if !head.starts_with('>') {
                    return false;
                }
                let t = head.trim_start_matches('>').trim_start_matches('|');
                let target = if t.is_empty() { args.get(k + 1).map(String::as_str).unwrap_or("") } else { t };
                target != "/dev/null"
            });
            if !read_only_here || redirect {
                return Some("기준 폴더를 알 수 없는 cd(변수 · 명령 치환 · 글롭) 뒤에는 읽기 명령만 씁니다. cd를 글자 그대로 쓰거나 절대 경로로 따로 실행합니다".into());
            }
        }
        for here in bases.clone() {
            let cwd = here.as_path();
            if let Some(why) = segment_one(root, &argv0, args, cwd, subagent, depth) {
                return Some(why);
            }
        }
    }
    None
}

/// 조각 하나(감싸기를 벗긴 명령 이름 · 인자)를 기준 폴더 하나로 판정한다
fn segment_one(root: &Path, argv0: &str, args: &[String], cwd: &Path, subagent: bool, depth: usize) -> Option<String> {
    let argv0 = argv0.to_string();
    {
        // sh -c "…" 안쪽도 같은 규칙으로
        if ["sh", "bash", "zsh", "dash"].contains(&argv0.as_str()) {
            if let Some(k) = args.iter().position(|a| a == "-c" || (a.starts_with('-') && a.ends_with('c') && !a.starts_with("--"))) {
                if let Some(inner) = args.get(k + 1) {
                    if let Some(why) = segment_rules(root, inner, cwd, subagent, depth + 1) {
                        return Some(why);
                    }
                }
            }
        }
        if argv0 == "eval" {
            if let Some(why) = segment_rules(root, &args.join(" "), cwd, subagent, depth + 1) {
                return Some(why);
            }
        }
        // 커밋 전 점검 끄기: commit -n(묶음 플래그 포함), git config로 hooksPath · alias 바꾸기
        if argv0 == "git" {
            let sub = git_cmd(args);
            if sub == "commit" && args.iter().any(|a| a.starts_with('-') && !a.starts_with("--") && a[1..].chars().take_while(|c| c.is_ascii_alphabetic()).any(|c| c == 'n') && !a.starts_with("-m") && !a.starts_with("-F")) {
                return Some("커밋 전 점검 건너뛰기(commit -n)는 쓰지 않습니다".into());
            }
            if sub == "config" && args.iter().any(|a| { let l = a.to_lowercase(); l.contains("core.hookspath") || l.starts_with("alias.") }) {
                return Some("git 설정으로 커밋 전 점검 · 명령 별칭을 바꾸지 않습니다".into());
            }
        }
        // 인터프리터 인라인 코드(python -c · node -e …): 보호 경로와 쓰기 동작이 함께 보이면 막는다
        if ["python", "python3", "node", "ruby", "osascript", "php", "deno", "bun", "perl"].iter().any(|p| argv0 == *p || argv0.starts_with("python3.")) {
            let code = args.join(" ");
            let writes = ["write", "unlink", "remove", "rename", "rmtree", "replace", "truncate", "system", "subprocess", "popen", "spawn", "exec", "copy", "move", "chmod", "symlink", "touch", "mkdir", "'w", "\"w", "'a", "\"a", "'x", ">"];
            if writes.iter().any(|w| code.contains(w)) {
                let tok = fancy_regex::Regex::new(r#"[^\s"'`<>|;(){}=,\[\]]+"#).ok()?;
                for m in tok.find_iter(&code).flatten() {
                    if let Some(rel) = rel_of(root, m.as_str(), cwd) {
                        if let Some(why) = write_rule(root, &rel, subagent) {
                            return Some(why);
                        }
                    }
                }
            }
        }
        // awk · sed · perl은 프로그램 글 안에서 파일을 쓸 수 있다(print > "f", system(), sed w). 프로그램 안에 보호 경로가 보이면 막는다
        if ["awk", "gawk", "nawk", "sed", "gsed", "perl"].contains(&argv0.as_str()) {
            let tok = fancy_regex::Regex::new(r#"[^\s"'<>|;(){}=,]+"#).ok()?;
            for a in args.iter().filter(|a| a.contains('/') && (a.contains('>') || a.contains("system") || a.contains(' ') || a.contains('{') || a.contains(';'))) {
                for m in tok.find_iter(a).flatten() {
                    if let Some(rel) = rel_of(root, m.as_str(), cwd) {
                        if let Some(why) = write_rule(root, &rel, subagent) {
                            return Some(why);
                        }
                    }
                }
            }
        }
        let find_delete = argv0 == "find" && args.iter().any(|a| a == "-delete" || a == "-exec");
        let in_place = argv0 == "sed" && args.iter().any(|a| a.starts_with("-i") || a == "--in-place") || argv0 == "perl" && args.iter().any(|a| a.starts_with("-i"));
        let mut k = 0;
        while k < args.len() {
            let a = &args[k];
            // 리디렉션 대상: > >> >| 2> &> N>file 꼴
            let redir = fancy_regex::Regex::new(r"^(?:\d|&)?>{1,2}\|?(.*)$").ok()?.captures(a).ok().flatten().map(|m| m.get(1).map(|x| x.as_str().to_string()).unwrap_or_default());
            let (target, is_redirect) = match redir {
                Some(t) if t.is_empty() || t == "&" => {
                    k += 1;
                    (args.get(k).cloned().or_else(|| Some(String::new())), true)
                }
                Some(t) => (Some(t), true),
                None => (Some(a.clone()), false),
            };
            k += 1;
            let Some(t) = target else { continue };
            if is_redirect && (t == "-" || t == "&-" || (t.len() > 1 && t.starts_with('&') && t[1..].chars().all(|c| c.is_ascii_digit()))) {
                continue; // 2>&1 · >&2 · >&- 는 파일 디스크립터 복제 · 닫기
            }
            let t = if is_redirect { t.trim_start_matches('&').to_string() } else { t }; // >&파일 은 파일 쓰기
            if is_redirect && t.trim().is_empty() {
                return Some("리디렉션 대상을 알 수 없어 막습니다. 대상 파일을 붙여 씁니다".into());
            }
            if t.starts_with('-') && !is_redirect {
                continue;
            }
            let Some(rel) = rel_of(root, &t, cwd) else {
                // 위키 밖: 실행 파일 덮기는 누구든, 서브에이전트는 어떤 쓰기도 막는다
                // git config · branch · tag · remote는 읽기도 쓰기도 되므로 위키 밖에서는 인자 없는 꼴(목록 보기)만 읽기로 본다
                let git_read = argv0 == "git" && git_read_only(args);
                let writes = is_redirect || !(READONLY.contains(&argv0.as_str()) && !in_place || git_read);
                if writes {
                    if let Some(why) = outside_rule(&t, cwd, subagent) {
                        return Some(why);
                    }
                }
                continue;
            };
            let raw = rel.to_lowercase().starts_with(&format!("{}/", wiki::RAW.to_lowercase())) || rel.eq_ignore_ascii_case(wiki::RAW);
            let git_rm = argv0 == "git" && args.first().map(|g| g == "rm" || g == "mv").unwrap_or(false);
            if raw && (DELETERS.contains(&argv0.as_str()) || find_delete || git_rm) {
                return Some("원본(0.RAW)은 지우거나 옮기지 않습니다".into());
            }
            let Some(why) = write_rule(root, &rel, subagent) else { continue };
            let readonly = READONLY.contains(&argv0.as_str()) && !in_place && !find_delete || argv0 == "git" && (git_read_only(args) || ["add", "commit"].contains(&git_sub(args)));
            if is_redirect || !readonly {
                return Some(why);
            }
        }
    }
    None
}

/// Windows의 Git Bash 명령 경로를 OS 경로로 돌린다: `/c/Users/…` → `C:/Users/…`, `/tmp/…` → %TEMP%\…
/// (Git Bash의 /tmp는 사용자 임시 폴더다). 다른 OS는 그대로다.
fn bash_path(p: &str) -> String {
    if !cfg!(windows) {
        return p.to_string();
    }
    let b = p.as_bytes();
    if b.len() >= 2 && b[0] == b'/' && b[1].is_ascii_alphabetic() && (b.len() == 2 || b[2] == b'/') {
        return format!("{}:/{}", (b[1] as char).to_ascii_uppercase(), p.get(3..).unwrap_or(""));
    }
    if p == "/tmp" || p.starts_with("/tmp/") {
        return format!("{}{}", std::env::temp_dir().to_string_lossy().trim_end_matches(['\\', '/']), &p[4..]);
    }
    p.to_string()
}

/// 위키 밖 쓰기 판정: yw-wiki 실행 파일은 누구든 막고, 서브에이전트는 /dev/null 말고 다 막는다
fn outside_rule(p: &str, cwd: &Path, subagent: bool) -> Option<String> {
    let p = bash_path(p);
    let p = p.as_str();
    let path = if p.starts_with('~') { wiki::expand(p) } else if Path::new(p).is_absolute() { PathBuf::from(p) } else { cwd.join(p) };
    let canon = |x: &Path| x.parent().and_then(|d| wiki::canonical(d).ok()).map(|d| d.join(x.file_name().unwrap_or_default())).unwrap_or(x.to_path_buf());
    // Windows는 실행 파일이 yw-wiki.exe이고 명령에는 .exe 없이 쓰기도 하며 대소문자를 가리지 않는다. 그 차이를 빼고 견준다.
    let key = |x: &Path| {
        let s = canon(x).to_string_lossy().replace('\\', "/");
        if cfg!(windows) { s.to_lowercase().trim_end_matches(".exe").to_string() } else { s }
    };
    let bin = key(&wiki::home().join(".local").join("bin").join("yw-wiki"));
    if key(&path) == bin || std::env::current_exe().ok().map(|e| key(&path) == key(&e)).unwrap_or(false) {
        return Some("yw-wiki 실행 파일은 install.sh · yw-wiki setting upgrade로만 바꿉니다".into());
    }
    if subagent && p != "/dev/null" {
        return Some("서브에이전트는 위키 밖에 쓰지 않습니다. 결과는 1.WIKI_CHANGES/<batch>/scan/<원천 id>.json에만 씁니다".into());
    }
    None
}

/// (조각, 뒤 구분자 "&&" · "||" · ";" · "|" · "\n" · ""). 따옴표 밖에서만 자르되, 셸과 해석이 어긋날 수 있으면
/// ($'…' ANSI 따옴표 · 닫히지 않은 따옴표 · shlex가 못 읽는 조각) 따옴표 안까지 모든 구분자에서 자른다
fn split_segments(cmd: &str) -> Vec<(String, String)> {
    let (parts, open) = split_quoted(cmd);
    let suspicious = open || cmd.contains("$'") || cmd.contains("$\"") || parts.iter().any(|(p, _)| shlex::split(p).is_none());
    if !suspicious {
        return parts;
    }
    let mut out = vec![];
    let re = fancy_regex::Regex::new(r"&&|\|\||[;|\n]").unwrap();
    let mut last = 0;
    for m in re.find_iter(cmd).flatten() {
        out.push((cmd[last..m.start()].to_string(), m.as_str().to_string()));
        last = m.end();
    }
    out.push((cmd[last..].to_string(), String::new()));
    out.into_iter().filter(|(s, _)| !s.trim().is_empty()).collect()
}

/// 따옴표(' ") 밖의 구분자에서 자른다. (조각들, 끝에 따옴표가 열려 있는지)
fn split_quoted(cmd: &str) -> (Vec<(String, String)>, bool) {
    let mut out = vec![];
    let mut cur = String::new();
    let (mut sq, mut dq, mut esc) = (false, false, false);
    let cs: Vec<char> = cmd.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if esc {
            cur.push(c);
            esc = false;
        } else if c == '\\' && !sq {
            cur.push(c);
            esc = true;
        } else if c == '\'' && !dq {
            sq = !sq;
            cur.push(c);
        } else if c == '"' && !sq {
            dq = !dq;
            cur.push(c);
        } else if !sq && !dq && (c == ';' || c == '\n' || c == '|' || (c == '&' && cs.get(i + 1) == Some(&'&'))) {
            let sep = if c == '&' {
                i += 1;
                "&&"
            } else if c == '|' && cs.get(i + 1) == Some(&'|') {
                i += 1;
                "||"
            } else if c == '|' {
                "|"
            } else if c == ';' {
                ";"
            } else {
                "\n"
            };
            out.push((std::mem::take(&mut cur), sep.to_string()));
        } else {
            cur.push(c);
        }
        i += 1;
    }
    out.push((cur, String::new()));
    (out.into_iter().filter(|(s, _)| !s.trim().is_empty()).collect(), sq || dq)
}

/// git의 하위 명령(앞의 -C <경로> · -c <설정> · --옵션은 건너뜀)
fn git_sub(args: &[String]) -> &str {
    // 값 없는 안전한 전역 옵션만 건너뛴다. -C <경로>는 값을 건너뛴다. 그 밖(-c · --exec-path · --git-dir · 모르는 옵션)은 ""
    const SAFE: &[&str] = &["--no-pager", "-P", "--no-replace-objects", "--literal-pathspecs", "--glob-pathspecs", "--noglob-pathspecs", "--icase-pathspecs", "--no-optional-locks"];
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "-C" {
            i += 2;
        } else if SAFE.contains(&a) {
            i += 1;
        } else if a.starts_with('-') {
            return "";
        } else {
            return a;
        }
    }
    ""
}

/// git의 하위 명령 이름(옵션 · 그 값을 건너뜀). 쓰기 판정(commit -n · config)에 쓴다
fn git_cmd(args: &[String]) -> &str {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if ["-C", "-c", "--git-dir", "--work-tree", "--namespace", "--config-env", "--exec-path", "--attr-source"].contains(&a) {
            i += 2;
        } else if a.starts_with('-') {
            i += 1;
        } else {
            return a;
        }
    }
    ""
}

/// git 읽기 전용 하위 명령
const GIT_READ: &[&str] = &["log", "show", "diff", "status", "blame", "ls-files", "grep", "rev-parse", "rev-list", "merge-base", "cat-file", "describe", "shortlog", "ls-tree", "branch", "tag", "remote", "config"];

/// git 명령이 읽기만 하는가. config · branch · tag · remote는 하위 명령 뒤 인자가 모두 좁은 허용 목록일 때만
fn git_read_only(args: &[String]) -> bool {
    let sub = git_sub(args);
    if !GIT_READ.contains(&sub) {
        return false;
    }
    let Some(pos) = args.iter().position(|a| a == sub) else { return false };
    let rest: Vec<&str> = args[pos + 1..].iter().map(String::as_str).collect();
    match sub {
        "config" => match rest.as_slice() {
            ["--list"] | ["-l"] | ["--get", _] | ["--get-all", _] | ["--show-origin", "--list"] => true,
            _ => false,
        },
        "branch" => rest.iter().all(|a| ["--show-current", "-v", "-vv", "--list", "-a", "-r"].contains(a)),
        "tag" => rest.iter().all(|a| ["--list", "-l"].contains(a)),
        "remote" => matches!(rest.as_slice(), [] | ["-v"] | ["get-url", _]),
        _ => true,
    }
}

fn base(w: &str) -> String {
    w.rsplit('/').next().unwrap_or(w).to_string()
}

fn main_model_is_top(transcript: &str) -> bool {
    // 대화 기록의 마지막 assistant 메시지 모델이 최상위(opus) 계열인가
    let text = wiki::read(Path::new(transcript));
    text.lines().rev().take(400).find_map(|l| {
        let v: Value = serde_json::from_str(l).ok()?;
        v["message"]["model"].as_str().map(|m| m.contains("opus"))
    }).unwrap_or(false)
}

fn agent_rules(root: &Path, c: &Call) -> Option<String> {
    let kind = c.input["subagent_type"].as_str().or_else(|| c.input["agent_type"].as_str()).unwrap_or("").to_string();
    if !AGENTS.contains(&kind.as_str()) {
        return Some(format!("범용 에이전트('{}')는 쓰지 않습니다. 전용 에이전트(source-searcher · connector-searcher · wiki-finder · wiki-analyst)만 띄우고, 띄우기가 실패하면 메인이 같은 절차로 직접 합니다", if kind.is_empty() { "종류 없음" } else { &kind }));
    }
    if c.input.get("model").map(|m| !m.is_null() && m.as_str() != Some("")).unwrap_or(false) {
        return Some("전용 에이전트의 모델 · 추론 등급은 에이전트 파일이 정합니다. model을 지정하지 않습니다".into());
    }
    if kind == "wiki-analyst" && main_model_is_top(&c.transcript) {
        return Some("메인이 최상위 모델이면 판단 에이전트를 띄우지 않고 메인이 카드로 직접 판단합니다".into());
    }
    let st = load_state(root, &c.session);
    let running: Vec<String> = st["running"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    if running.len() >= MAX_AGENTS {
        return Some(format!("전용 에이전트는 한 번에 {MAX_AGENTS}개까지입니다. 끝난 뒤 띄웁니다"));
    }
    if !READERS.contains(&kind.as_str()) && running.iter().any(|r| *r == kind) {
        return Some(format!("{kind}는 한 번에 하나만 띄웁니다(읽기 에이전트만 원천마다 함께)"));
    }
    None
}

fn read_rules(root: &Path, c: &Call, cwd: &Path) -> Option<String> {
    let p = c.input["file_path"].as_str().unwrap_or("");
    let rel = rel_of(root, p, cwd)?;
    if !rel.starts_with(&format!("{}/", wiki::WIKI)) || !rel.ends_with(".md") {
        return None;
    }
    if c.agent_id.is_empty() {
        let st = load_state(root, &c.session);
        let started = st["skills"].as_array().map(|a| !a.is_empty()).unwrap_or(false);
        if !started {
            return Some("위키를 읽거나 찾으려면 먼저 스킬을 시작합니다(찾기 yw-wiki-query · 업데이트 yw-wiki-update · 갱신 yw-wiki-ingest · 동기화 yw-wiki-sync)".into());
        }
    }
    let lines = wiki::read(&root.join(&rel)).lines().count();
    if lines > 200 && c.input["limit"].is_null() && c.input["offset"].is_null() && !rel.ends_with("/index.md") {
        return Some(format!("{lines}줄 페이지는 통째로 읽지 않습니다. yw-wiki search가 가리킨 범위(offset · limit)만 읽습니다"));
    }
    None
}

/// 표식 줄 → 지킬 규칙
fn marker_rules(text: &str) -> Vec<String> {
    let mut out = vec![];
    for l in text.lines().map(str::trim) {
        match l {
            "NEXT=sync" => out.push("NEXT=sync: yw-wiki sync를 돌린 뒤 같은 명령을 다시 실행한다. grep · 다른 도구로 돌아가지 않는다".to_string()),
            "NEXT=wait" => out.push("NEXT=wait: 세션 시작 동기화가 끝날 때까지 기다렸다 다시 실행한다. sync를 따로 돌리지 않는다".into()),
            "NEXT=report" => out.push("NEXT=report: 멈춘 이유를 사람에게 그대로 알리고 멈춘다(고친 파일 · 브랜치는 지우거나 stash하지 않는다)".into()),
            _ if l.starts_with("ASK_NOW=") => {
                // 정확히 ASK_NOW=<숫자 1~2자리>일 때만, 숫자만 고정 문구에 넣는다(바깥 글을 그대로 옮기지 않는다)
                let n = &l["ASK_NOW=".len()..];
                if (1..=2).contains(&n.len()) && n.chars().all(|c| c.is_ascii_digit()) {
                    out.push(format!(
                        "ASK_NOW={n}: 같은 응답에서 바로 질문을 보낸다(reading.md 묻기). 3개씩, 질문마다 추천과 이유, 답하는 법은 목록 뒤에 한 번. \"질문할까요?\"라고 되묻지 않는다"
                    ));
                }
            }
            _ => {}
        }
    }
    out.dedup();
    out
}

fn parse(raw: Value, tool_kind: &str) -> Call {
    let event = raw["hook_event_name"].as_str().unwrap_or("").to_string();
    let name = raw["tool_name"].as_str().unwrap_or("").to_string();
    let tool = match name.as_str() {
        "Agent" | "Task" | "spawn_agent" => "agent",
        "Bash" | "exec_command" | "shell" => "shell",
        "Write" | "Edit" | "MultiEdit" | "NotebookEdit" | "apply_patch" => "write",
        "Read" => "read",
        "Skill" => "skill",
        _ if name.starts_with("mcp__") => "mcp",
        _ => "other",
    }
    .to_string();
    let _ = tool_kind;
    Call {
        event,
        tool,
        input: raw["tool_input"].clone(),
        agent_id: raw["agent_id"].as_str().unwrap_or("").to_string(),
        session: raw["session_id"].as_str().unwrap_or("").to_string(),
        transcript: raw["transcript_path"].as_str().unwrap_or("").to_string(),
        raw,
    }
}

/// apply_patch 본문의 파일 줄(Add · Update · Delete File)
fn patch_paths(patch: &str) -> Vec<String> {
    patch.lines().filter_map(|l| l.strip_prefix("*** Add File: ").or_else(|| l.strip_prefix("*** Update File: ")).or_else(|| l.strip_prefix("*** Delete File: "))).map(|s| s.trim().to_string()).collect()
}

fn judge(root: &Path, c: &Call) {
    let cwd = c.raw["cwd"].as_str().map(PathBuf::from).unwrap_or_else(|| root.to_path_buf());
    let sub = !c.agent_id.is_empty();
    match (c.event.as_str(), c.tool.as_str()) {
        ("PreToolUse", "write") => {
            let mut targets: Vec<String> = ["file_path", "notebook_path"].iter().filter_map(|k| c.input[*k].as_str().map(String::from)).collect();
            if let Some(p) = c.input["command"].as_str().or_else(|| c.input["patch"].as_str()) {
                targets.extend(patch_paths(p));
            }
            for t in targets {
                let why = match rel_of(root, &t, &cwd) {
                    Some(rel) => write_rule(root, &rel, sub),
                    None => outside_rule(&t, &cwd, sub),
                };
                if let Some(why) = why {
                    return deny(c, &why);
                }
            }
        }
        ("PreToolUse", "shell") => {
            let cmd = c.input["command"].as_str().or_else(|| c.input["cmd"].as_str()).unwrap_or("");
            if let Some(why) = shell_rules(root, cmd, &cwd, sub) {
                return deny(c, &why);
            }
        }
        ("PreToolUse", "agent") => {
            if let Some(why) = agent_rules(root, c) {
                return deny(c, &why);
            }
        }
        ("PreToolUse", "read") => {
            if let Some(why) = read_rules(root, c, &cwd) {
                return deny(c, &why);
            }
        }
        ("PreToolUse", "skill") => {
            let s = c.input["skill"].as_str().unwrap_or("").to_string();
            if s.starts_with("yw-wiki-") || s.ends_with(":yw-wiki-query") {
                let mut st = load_state(root, &c.session);
                if let Some(a) = st["skills"].as_array_mut() {
                    if !a.iter().any(|x| x == &json!(s)) {
                        a.push(json!(s));
                    }
                }
                save_state(root, &c.session, &st);
            }
        }
        ("PostToolUse" | "PostToolUseFailure", "shell") => {
            let cmd = c.input["command"].as_str().or_else(|| c.input["cmd"].as_str()).unwrap_or("");
            if !cmd.contains("yw-wiki") {
                return;
            }
            // 출력은 문자열이거나 {stdout, stderr, output} 객체다. 실패 이벤트는 error에 담긴다
            let text_of = |v: &Value| -> String {
                match v {
                    Value::String(s) => s.clone(),
                    Value::Object(o) => ["stdout", "stderr", "output", "content"].iter().filter_map(|k| o.get(*k).and_then(|x| x.as_str())).collect::<Vec<_>>().join("\n"),
                    _ => String::new(),
                }
            };
            let out = format!("{}\n{}", text_of(&c.raw["tool_response"]), text_of(&c.raw["error"]));
            let rules = marker_rules(&out);
            if rules.is_empty() {
                return;
            }
            let mut st = load_state(root, &c.session);
            let told: Vec<String> = st["told"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
            let fresh: Vec<String> = rules.into_iter().filter(|r| !told.contains(r)).collect();
            if fresh.is_empty() {
                return;
            }
            if let Some(a) = st["told"].as_array_mut() {
                a.extend(fresh.iter().map(|r| json!(r)));
            }
            save_state(root, &c.session, &st);
            println!("{}", json!({"hookSpecificOutput": {"hookEventName": c.event, "additionalContext": format!("[하네스] {}", fresh.join(" / "))}}));
        }
        ("SubagentStart", _) => {
            let kind = c.raw["agent_type"].as_str().unwrap_or("").to_string();
            let mut st = load_state(root, &c.session);
            if let Some(a) = st["running"].as_array_mut() {
                a.push(json!(kind));
            }
            save_state(root, &c.session, &st);
        }
        ("SubagentStop", _) => {
            let kind = c.raw["agent_type"].as_str().unwrap_or("").to_string();
            let msg = c.raw["last_assistant_message"].as_str().unwrap_or("");
            let mut st = load_state(root, &c.session);
            let key = format!("long:{}", c.agent_id);
            let already = st["told"].as_array().map(|a| a.iter().any(|x| x == &json!(key))).unwrap_or(false);
            if READERS.contains(&kind.as_str()) && msg.chars().count() > 1500 && !already {
                if let Some(a) = st["told"].as_array_mut() {
                    a.push(json!(key));
                }
                save_state(root, &c.session, &st);
                return deny(c, "읽기 에이전트는 대화로 길게 답하지 않습니다. 결과는 결과 파일(scan/<원천 id>.json)에 쓰고 한 줄 요약만 돌려줍니다");
            }
            if let Some(a) = st["running"].as_array_mut() {
                if let Some(i) = a.iter().position(|x| x == &json!(kind)) {
                    a.remove(i);
                }
            }
            save_state(root, &c.session, &st);
        }
        ("PostCompact", _) => {
            let mut st = load_state(root, &c.session);
            st["told"] = json!([]);
            save_state(root, &c.session, &st);
        }
        _ => {}
    }
}

pub fn main(args: &[String]) -> i32 {
    let tool_kind = args.iter().position(|a| a == "--tool").and_then(|i| args.get(i + 1)).cloned().unwrap_or_else(|| "claude".into());
    let mut buf = String::new();
    if std::io::stdin().read_to_string(&mut buf).is_err() {
        return 0;
    }
    let Ok(raw) = serde_json::from_str::<Value>(&buf) else { return 0 };
    let cwd = raw["cwd"].as_str().map(PathBuf::from).unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
    // 위키 루트(wiki.toml이 있는 가장 가까운 폴더)가 아니면 판정하지 않는다
    let mut root = None;
    let mut d = Some(cwd.as_path());
    while let Some(x) = d {
        if x.join("wiki.toml").exists() && x.join(".wiki-setting.toml").exists() {
            root = Some(x.to_path_buf());
            break;
        }
        d = x.parent();
    }
    let Some(root) = root else { return 0 };
    let c = parse(raw, &tool_kind);
    judge(&root, &c);
    0
}
