//! 업데이트 조사 파이프라인. 모델 없이 할 수 있는 일(원천 고르기 · 읽을 목록 · 규모 추정 · 결과 검사 · 조사 기록 합치기 · 후보 카드)을 맡는다.
//! 읽고 판단하는 일은 읽기 에이전트(source-searcher · connector-searcher)와 메인이 한다. 파일은 1.WIKI_CHANGES/<batch>/ 아래(Git 밖).
use crate::wiki;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const HELP: &str = "yw-wiki scan <단계> <batch> …   (batch: YYYY-MM-DD-<주제>)
  select <batch> [--since D] [--sources id,…]
                                    인자 없이: 이 PC에서 기간 안에 내 작업이 있는 곳(내 커밋이 있는 저장소 · Claude/Codex 세션 폴더 · 원본)을
                                    찾아 후보로 보인다(scan/candidates.json). --sources: 사람이 요청한 작업(방금 한 작업 · 이름을 댄 작업)의 원천만 scan/select.json에 남긴다
  list <batch> [--since YYYY-MM-DD] 고른 원천마다 기간 안에 바뀐 것(내 커밋 · 세션 · 문서 · 원본)을 scan/<id>.seen.json에
  estimate <batch>                  읽을 건수 · 크기로 시간 · 토큰을 추정해 scan/estimate.json에 남기고 알린다
  precheck <batch>                  읽기 에이전트 결과(scan/<id>.json)를 검사한다: 분류 · 대조 · 로컬 근거 · 읽을 목록 누락
  merge <batch>                     select · seen · 결과를 inventory.json으로 합친다
  record <batch>                    이번 판정을 1.WIKI_CHANGES/seen.json 장부에 더한다(다음 조사가 바뀐 것만 연다)
  usage <batch> --step <단계> [--secs N] [--tokens N]   시간 · 토큰을 scan/usage.jsonl에 더한다
  candidates <batch>                반영 · 질문 후보 카드(분류별)를 낸다
원천은 등록하지 않는다. 업데이트는 사람이 요청한 작업만 넣으므로 후보 전체를 묻지 않고 요청에 맞는 원천만 고른다. 후보 찾는 곳은 wiki.toml [scan] roots(기본 ~/Desktop · ~/workspace · ~/Documents, 깊이 4)와
~/.claude/projects · ~/.codex/sessions. 늘 쓰는 곳을 고정하려면 [sources.<id>] kind = code | claude | codex | documents, path = …(선택).
내 작성자는 wiki.toml [me] names와 git user.name · user.email(실행할 때만 읽고 남기지 않는다).";

pub const INVENTORY_HELP: &str = "yw-wiki inventory <1.WIKI_CHANGES/<batch>/inventory.json> [--require-complete]
조사 기록 형식을 검사한다. --require-complete는 파이프라인도 본다: 고른 원천(scanned · partial)마다 scan/<id>.seen.json과
결과 scan/<id>.json이 있고, 읽을 목록의 항목이 모두 reviewed이며, scan/usage.jsonl이 있어야 완료다.
종료 0 완료 · 2 유효하지만 미완료 · 1 형식 오류. to_apply(new · update · same · duplicate) · to_ask(conflict · ask) 수를 낸다.";

pub const SESSION_HELP: &str = "yw-wiki session --list <원천 id> --since YYYY-MM-DD   기간 안에 바뀐 세션 파일(내가 연 것)
yw-wiki session <세션 파일> [--start N] [--end M] [--tools]   사람 발화(와 --tools면 도구 결과 요약)를 줄 번호와 함께";

const CLASSES: &[&str] = &["new", "update", "same", "duplicate", "conflict", "ask", "out_of_scope"];

fn batch_dir(root: &Path, batch: &str) -> Option<PathBuf> {
    if batch.is_empty() || !batch.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        println!("batch 이름은 영문 소문자 · 숫자 · 하이픈(예: 2026-11-30-recorder)");
        return None;
    }
    Some(root.join(wiki::CHANGES).join(batch))
}

fn rj(p: &Path) -> Value {
    serde_json::from_str(&wiki::read(p)).unwrap_or(Value::Null)
}

fn wj(p: &Path, v: &Value) {
    let _ = std::fs::create_dir_all(p.parent().unwrap());
    let _ = std::fs::write(p, serde_json::to_string_pretty(v).unwrap_or_default() + "\n");
}

/// (id, kind, path)
pub fn sources(root: &Path) -> Vec<(String, String, String)> {
    let conf = wiki::config(root);
    let mut out = vec![("raw".to_string(), "raw".to_string(), wiki::RAW.to_string())];
    if let Some(t) = conf.get("sources").and_then(|v| v.as_table()) {
        for (id, v) in t {
            if !wiki::safe_segment(id) {
                continue;
            }
            let kind = v.get("kind").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("").to_string();
            out.push((id.clone(), kind, path));
        }
    }
    out
}

fn my_names(root: &Path) -> Vec<String> {
    let mut n = wiki::tlist(&wiki::config(root), &["me", "names"]);
    for k in ["user.name", "user.email"] {
        let u = wiki::out(&wiki::git(root, &["config", k])).trim().to_string();
        if !u.is_empty() && !n.contains(&u) {
            n.push(u);
        }
    }
    n
}

/// 후보 id: 영문 소문자 · 숫자 · 하이픈만
fn slug(prefix: &str, name: &str) -> String {
    let mut s: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    while s.contains("--") {
        s = s.replace("--", "-");
    }
    let s = s.trim_matches('-');
    if s.is_empty() { prefix.to_string() } else { format!("{prefix}-{s}") }
}

/// 깊이 제한으로 저장소(.git이 있는 폴더)를 찾는다. 무거운 폴더 · 숨은 폴더는 건너뛴다
fn find_repos(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if dir.join(".git").exists() {
        out.push(dir.to_path_buf());
        return;
    }
    if depth == 0 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut subs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir() && !p.is_symlink()).collect();
    subs.sort();
    for p in subs {
        let n = wiki::name(&p);
        if n.starts_with('.') || ["node_modules", "target", "Library", "dist", "build", "vendor", "Pods"].contains(&n.as_str()) {
            continue;
        }
        find_repos(&p, depth - 1, out);
    }
}

/// 운영 브랜치: 원격 기본 브랜치(origin/HEAD)를 먼저 본다. PR로 합친 커밋은 원격에만 있고 로컬 main은 뒤처져 있기 쉽다.
/// 원격이 없으면 origin/main · origin/master, 그다음 로컬 main · master, 다 없으면 HEAD
fn main_branch(repo: &Path) -> String {
    let remote_head = wiki::out(&wiki::git(repo, &["symbolic-ref", "-q", "--short", "refs/remotes/origin/HEAD"])).trim().to_string();
    if !remote_head.is_empty() {
        return remote_head;
    }
    ["origin/main", "origin/master", "main", "master"].into_iter().find(|b| wiki::git(repo, &["rev-parse", "--verify", "-q", b]).status.success()).unwrap_or("HEAD").to_string()
}

/// git `--since` 값. 시각 없는 날짜(YYYY-MM-DD)는 git이 "그날 지금 시각"으로 읽어 그날 앞 시각 커밋을 빠뜨리므로 자정을 붙인다
fn since_arg(since: &str) -> String {
    let date_only = since.len() == 10 && since.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
    if date_only { format!("--since={since} 00:00:00") } else { format!("--since={since}") }
}

/// 저장소 운영 브랜치(main_branch)에서 기간 안의 내 커밋 (해시, 날짜, 제목)
fn my_commits(repo: &Path, names: &[String], since: &str) -> Vec<(String, String, String)> {
    let mut out = vec![];
    if names.is_empty() {
        return out;
    }
    let mut args: Vec<String> = vec!["log".into(), main_branch(repo), since_arg(since), "--format=%H\t%ad\t%s".into(), "--date=short".into()];
    args.extend(names.iter().map(|n| format!("--author={n}")));
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    for l in wiki::out(&wiki::git(repo, &a)).lines() {
        let f: Vec<&str> = l.splitn(3, '\t').collect();
        if f.len() == 3 {
            out.push((f[0].to_string(), f[1].to_string(), f[2].to_string()));
        }
    }
    out
}

/// 기간 안에 내 작업이 있는 곳: (id, kind, path, 건수). 원본과 고정 원천([sources])은 건수가 0이어도 보인다
fn discover(root: &Path, since: &str) -> Vec<(String, String, String, usize)> {
    let names = my_names(root);
    let wiki_root = std::fs::canonicalize(root).unwrap_or(root.to_path_buf());
    let mut out: Vec<(String, String, String, usize)> = vec![];
    let push = |out: &mut Vec<(String, String, String, usize)>, id: String, kind: &str, path: String, n: usize| {
        let mut cand = id.clone();
        let mut k = 2;
        while out.iter().any(|o| o.0 == cand) {
            cand = format!("{id}-{k}");
            k += 1;
        }
        out.push((cand, kind.to_string(), path, n));
    };
    let unref = crate::sync::unreferenced_raw(root);
    let raw_n = wiki::walk(&root.join(wiki::RAW)).into_iter().filter(|p| wiki::is_md(p) && (mtime_since(p, since) || unref.contains(&p.strip_prefix(root).unwrap_or(p).to_string_lossy().replace('\\', "/")))).count();
    push(&mut out, "raw".into(), "raw", wiki::RAW.into(), raw_n);
    for (id, kind, path) in sources(root).into_iter().filter(|(id, _, _)| id != "raw") {
        push(&mut out, id, &kind, path, 0);
    }
    let fixed: Vec<PathBuf> = out.iter().map(|o| std::fs::canonicalize(wiki::expand(&o.2)).unwrap_or(wiki::expand(&o.2))).collect();
    let mut roots = wiki::tlist(&wiki::config(root), &["scan", "roots"]);
    if roots.is_empty() {
        roots = vec!["~/Desktop".into(), "~/workspace".into(), "~/Documents".into()];
    }
    let mut repos = vec![];
    for r in &roots {
        find_repos(&wiki::expand(r), 4, &mut repos);
    }
    repos.sort();
    repos.dedup();
    let origin = |r: &Path| wiki::out(&wiki::git(r, &["remote", "get-url", "origin"])).trim().trim_end_matches(".git").trim_end_matches('/').to_lowercase();
    let wiki_origin = origin(root);
    let mut seen_origins: Vec<String> = vec![];
    for repo in repos {
        let canon = std::fs::canonicalize(&repo).unwrap_or(repo.clone());
        if canon == wiki_root || fixed.contains(&canon) {
            continue; // 위키 자신은 원천이 아니다. 고정 원천은 위에 있다
        }
        // 같은 저장소의 다른 사본(같은 origin)은 처음 것 하나만
        let o = origin(&repo);
        if !o.is_empty() && (o == wiki_origin || seen_origins.contains(&o)) {
            continue;
        }
        let n = my_commits(&repo, &names, since).len();
        if n > 0 {
            if !o.is_empty() {
                seen_origins.push(o);
            }
            push(&mut out, slug("code", &wiki::name(&repo)), "code", repo.to_string_lossy().into_owned(), n);
        }
    }
    let home = wiki::home();
    // Claude는 프로젝트 경로의 구분자를 -로 바꿔 폴더 이름을 짓는다: /Users/me → -Users-me, C:\Users\me → C--Users-me
    let home_s = home.to_string_lossy();
    let user_prefix = if home_s.starts_with('/') {
        format!("-{}-", home_s.trim_start_matches('/').replace('/', "-"))
    } else {
        format!("{}-", home_s.replace([':', '\\', '/'], "-"))
    };
    let mut projs: Vec<PathBuf> = std::fs::read_dir(home.join(".claude").join("projects")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    projs.sort();
    for d in projs {
        let n = wiki::name(&d);
        // 임시 · 스크래치 · 워크트리 세션은 뺀다
        if n.starts_with("-private-") || n.contains("Library-Application-Support") || n.contains("-claude-spares") || n.contains("-claude-worktrees") {
            continue;
        }
        let cnt = std::fs::read_dir(&d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e == "jsonl").unwrap_or(false) && mtime_since(p, since)).count();
        if cnt > 0 {
            let short = n.strip_prefix(&user_prefix).unwrap_or(&n).trim_start_matches("Desktop-").to_string();
            push(&mut out, slug("claude", &short), "claude", d.to_string_lossy().into_owned(), cnt);
        }
    }
    let cx = home.join(".codex").join("sessions");
    let cnt = wiki::walk(&cx).into_iter().filter(|p| p.extension().map(|e| e == "jsonl").unwrap_or(false) && mtime_since(p, since)).count();
    if cnt > 0 {
        push(&mut out, "codex".into(), "codex", cx.to_string_lossy().into_owned(), cnt);
    }
    out
}

/// 이번 묶음에서 고른 원천 (id, kind, path). select.json의 picked, 없으면(옛 묶음) 고정 원천 중 고른 것
fn picked_sources(root: &Path, dir: &Path) -> Vec<(String, String, String)> {
    let sel = rj(&dir.join("scan").join("select.json"));
    if let Some(a) = sel["picked"].as_array() {
        return a.iter().filter_map(|v| Some((v["id"].as_str()?.to_string(), v["kind"].as_str()?.to_string(), v["path"].as_str()?.to_string()))).collect();
    }
    let ids = selected(dir);
    sources(root).into_iter().filter(|(id, _, _)| ids.contains(id)).collect()
}

fn opt<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(|s| s.as_str())
}

fn select(root: &Path, dir: &Path, args: &[String]) -> i32 {
    let cpath = dir.join("scan").join("candidates.json");
    let Some(chosen) = opt(args, "--sources") else {
        let since = opt(args, "--since").map(String::from).unwrap_or_else(|| default_since(root));
        let found = discover(root, &since);
        let list: Vec<Value> = found.iter().map(|(id, kind, path, n)| json!({"id": id, "kind": kind, "path": path, "count": n})).collect();
        wj(&cpath, &json!({"since": since, "candidates": list}));
        println!("{since} 이후 내 작업이 있는 곳 {}곳. 사람이 요청한 작업(이번 대화에서 방금 한 작업 · 이름을 댄 작업)의 원천만 고른다. 후보 전체를 묻지 않고, 어느 작업인지 불분명할 때만 묻는다. 고른 뒤: yw-wiki scan select <batch> --sources id,…", found.len());
        let home = wiki::home().to_string_lossy().into_owned();
        for (id, kind, path, n) in &found {
            let unit = match kind.as_str() {
                "code" => "커밋",
                "claude" | "codex" => "세션",
                _ => "파일",
            };
            println!("  {id}  {kind}  {n}{unit}  {}", path.replacen(&home, "~", 1));
        }
        return 0;
    };
    let cand = rj(&cpath);
    let Some(list) = cand["candidates"].as_array() else {
        println!("후보가 없다. 먼저 yw-wiki scan select <batch> [--since D]로 후보를 찾는다");
        return 1;
    };
    let picked: Vec<String> = chosen.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let unknown: Vec<&String> = picked.iter().filter(|p| !list.iter().any(|c| c["id"].as_str() == Some(p.as_str()))).collect();
    if !unknown.is_empty() {
        println!("후보에 없는 원천: {}", unknown.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "));
        return 1;
    }
    let entries: Vec<Value> = list.iter().filter(|c| picked.iter().any(|p| c["id"].as_str() == Some(p.as_str()))).map(|c| json!({"id": c["id"], "kind": c["kind"], "path": c["path"]})).collect();
    let ids: Vec<Value> = list.iter().map(|c| c["id"].clone()).collect();
    wj(&dir.join("scan").join("select.json"), &json!({"sources": picked, "picked": entries, "all": ids, "since": cand["since"], "full": picked.len() == ids.len()}));
    println!("고른 원천 {}개 기록: {} ({} 이후)", picked.len(), picked.join(", "), cand["since"].as_str().unwrap_or("?"));
    0
}

fn selected(dir: &Path) -> Vec<String> {
    rj(&dir.join("scan").join("select.json"))["sources"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

fn mtime_since(p: &Path, since: &str) -> bool {
    let Ok(m) = std::fs::metadata(p).and_then(|m| m.modified()) else { return false };
    let dt: chrono::DateTime<chrono::Local> = m.into();
    dt.format("%Y-%m-%d").to_string().as_str() >= since
}

fn default_since(root: &Path) -> String {
    // 마지막 update 기록의 날짜, 없으면 30일 전
    let log = wiki::read(&wiki::log_path(root));
    let re = wiki::regex!(r"(?m)^## \[(\d{4}-\d{2}-\d{2})\] update \|");
    if let Some(d) = re.captures_iter(&log).filter_map(|c| c.ok()).last().map(|c| c[1].to_string()) {
        return d;
    }
    let today = chrono::NaiveDate::parse_from_str(&wiki::today(), "%Y-%m-%d").unwrap_or_default();
    (today - chrono::Duration::days(30)).format("%Y-%m-%d").to_string()
}

fn list(root: &Path, dir: &Path, args: &[String]) -> i32 {
    let picked = selected(dir);
    if picked.is_empty() {
        println!("먼저 원천을 고른다: yw-wiki scan select <batch> --sources …");
        println!("NEXT=report");
        return crate::gate::STOP;
    }
    let sel_since = rj(&dir.join("scan").join("select.json"))["since"].as_str().map(String::from);
    let since = opt(args, "--since").map(String::from).or(sel_since).unwrap_or_else(|| default_since(root));
    let names = my_names(root);
    for (id, kind, path) in picked_sources(root, dir) {
        let base = if Path::new(&path).is_absolute() || path.starts_with('~') { PathBuf::from(wiki::expand(&path)) } else { root.join(&path) };
        let mut read: Vec<Value> = vec![];
        let mut status = "scanned";
        if !base.exists() {
            status = "unavailable";
        } else {
            match kind.as_str() {
                "code" => {
                    for (h, d, subj) in my_commits(&base, &names, &since) {
                        read.push(json!({"id": h, "reference": format!("{id}@{}", &h[..h.len().min(12)]), "date": d, "note": subj}));
                    }
                }
                "claude" | "codex" => {
                    for p in wiki::walk(&base).into_iter().filter(|p| p.extension().map(|e| e == "jsonl").unwrap_or(false) && mtime_since(p, &since)) {
                        let rel = p.strip_prefix(&base).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                        read.push(json!({"id": rel, "reference": format!("{id}:{rel}"), "bytes": std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0)}));
                    }
                }
                "raw" => {
                    let unref = crate::sync::unreferenced_raw(root);
                    for p in wiki::walk(&base).into_iter().filter(|p| wiki::is_md(p) && wiki::name(p) != "README.md") {
                        let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                        if unref.contains(&rel) || mtime_since(&p, &since) {
                            read.push(json!({"id": rel, "reference": rel, "bytes": std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0)}));
                        }
                    }
                }
                _ => {
                    for p in wiki::walk(&base).into_iter().filter(|p| mtime_since(p, &since) && !wiki::name(p).starts_with('.')) {
                        let rel = p.strip_prefix(&base).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                        read.push(json!({"id": rel, "reference": format!("{id}:{rel}"), "bytes": std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0)}));
                    }
                }
            }
        }
        // 지난 장부에 같은 참조 · 같은 크기가 있으면 다시 열지 않는다
        let ledger = rj(&root.join(wiki::CHANGES).join("seen.json"));
        let before = read.len();
        read.retain(|r| {
            let key = r["reference"].as_str().unwrap_or("");
            ledger[key]["bytes"] != r["bytes"] || ledger[key].is_null()
        });
        wj(&dir.join("scan").join(format!("{id}.seen.json")), &json!({"id": id, "kind": kind, "location": path, "since": since, "status": status, "read": read}));
        println!("{id} ({kind}): 읽을 것 {}건{}{}", read.len(), if before > read.len() { format!(" · 이미 본 것 {}건 제외", before - read.len()) } else { String::new() }, if status != "scanned" { format!(" · {status}") } else { String::new() });
    }
    0
}

fn estimate(dir: &Path) -> i32 {
    let mut items = 0u64;
    let mut bytes = 0u64;
    let mut per = vec![];
    for id in selected(dir) {
        let s = rj(&dir.join("scan").join(format!("{id}.seen.json")));
        let n = s["read"].as_array().map(|a| a.len() as u64).unwrap_or(0);
        let b: u64 = s["read"].as_array().map(|a| a.iter().map(|r| r["bytes"].as_u64().unwrap_or(4000)).sum()).unwrap_or(0);
        items += n;
        bytes += b;
        per.push(json!({"id": id, "items": n, "bytes": b}));
    }
    // 세션은 사람 발화만 읽으므로 크기의 1/10, 그 밖은 4바이트당 1토큰. 에이전트는 원천마다 병렬
    let tokens = bytes / 40 + items * 1500;
    let longest = per.iter().map(|p| p["items"].as_u64().unwrap_or(0)).max().unwrap_or(0);
    let minutes = (longest * 20).div_ceil(60).max(1);
    wj(&dir.join("scan").join("estimate.json"), &json!({"items": items, "tokens": tokens, "minutes": minutes, "sources": per, "at": wiki::today()}));
    println!("읽을 것 {items}건 · 예상 {minutes}분(가장 긴 원천 기준) · 약 {}만 토큰", tokens.div_ceil(10_000));
    0
}

fn results(dir: &Path) -> Vec<(String, Value)> {
    selected(dir).into_iter().map(|id| (id.clone(), rj(&dir.join("scan").join(format!("{id}.json"))))).collect()
}

fn precheck(root: &Path, dir: &Path) -> i32 {
    let mut errs = vec![];
    for (id, r) in results(dir) {
        let seen = rj(&dir.join("scan").join(format!("{id}.seen.json")));
        if seen["status"] == "unavailable" {
            continue;
        }
        let Some(items) = r["items"].as_array() else {
            errs.push(format!("{id}: 결과 파일 scan/{id}.json이 없거나 items가 없다"));
            continue;
        };
        for it in items {
            let ref_ = it["reference"].as_str().unwrap_or("");
            let cls = it["classification"].as_str().unwrap_or("");
            if it["status"] == "reviewed" && !CLASSES.contains(&cls) {
                errs.push(format!("{id}: {ref_} classification은 {} 중 하나", CLASSES.join(" · ")));
            }
            if it["status"] == "reviewed" && it["comparison"].as_str().unwrap_or("").trim().is_empty() {
                errs.push(format!("{id}: {ref_} comparison(기존 위키와 대조 결과)이 비어 있다"));
            }
            if ref_.starts_with('/') || ref_.starts_with('~') || ref_.starts_with("file:") || ref_.starts_with("obsidian:") {
                errs.push(format!("{id}: {ref_} 로컬 절대 경로는 근거가 아니다(위키 안 경로 · 커밋 · URL로)"));
            }
            if cls == "new" {
                // 위키에 같은 이름 페이지가 있으면 new가 아니다
                let title = it["page"].as_str().unwrap_or("");
                if !title.is_empty() && wiki::pages(root).iter().any(|(p, _)| wiki::stem(p) == title) {
                    errs.push(format!("{id}: {ref_} new인데 같은 이름 페이지 [[{title}]]가 이미 있다(update · same · duplicate로)"));
                }
            }
        }
        let got: Vec<&str> = items.iter().filter_map(|i| i["id"].as_str()).collect();
        for want in seen["read"].as_array().into_iter().flatten() {
            if let Some(w) = want["id"].as_str() {
                if !got.contains(&w) {
                    errs.push(format!("{id}: 읽을 목록의 {w}가 결과에 없다(unread로라도 남긴다)"));
                }
            }
        }
    }
    if errs.is_empty() {
        println!("사전 검사 통과");
        return 0;
    }
    for e in &errs {
        println!("{e}");
    }
    1
}

fn merge(root: &Path, dir: &Path) -> i32 {
    let mut all = picked_sources(root, dir);
    for s in sources(root) {
        if !all.iter().any(|(id, _, _)| *id == s.0) {
            all.push(s);
        }
    }
    let picked = selected(dir);
    let mut since = String::new();
    let mut srcs = vec![];
    for (id, kind, path) in &all {
        if !picked.contains(id) {
            srcs.push(json!({"id": id, "kind": kind, "location": path, "status": "not_applicable", "reason": "이번에 고르지 않음", "items": []}));
            continue;
        }
        let seen = rj(&dir.join("scan").join(format!("{id}.seen.json")));
        since = seen["since"].as_str().unwrap_or(&since).to_string();
        let r = rj(&dir.join("scan").join(format!("{id}.json")));
        let status = seen["status"].as_str().unwrap_or("scanned").to_string();
        srcs.push(json!({"id": id, "kind": kind, "location": path, "status": status, "reason": r["reason"].as_str().unwrap_or("기간 안의 내 작업을 읽고 위키와 대조"), "items": r["items"].clone()}));
    }
    let last = wiki::regex!(r"(?m)^## \[(\d{4}-\d{2}-\d{2})\] (?:update|ingest) \| (.*)$")
        .captures_iter(&wiki::read(&wiki::log_path(root)))
        .filter_map(|c| c.ok())
        .last()
        .map(|c| format!("log.md {} {}", &c[1], &c[2]))
        .unwrap_or_else(|| "unknown: 반영 기록 없음".into());
    let inv = json!({
        "version": 1,
        "period": {"from": format!("{since}T00:00:00+09:00"), "through": format!("{}T23:59:59+09:00", wiki::today())},
        "basis": {"last_apply": last, "last_full_review": if rj(&dir.join("scan").join("select.json"))["full"] == true { "이번 묶음(전체 원천)".to_string() } else { "unknown: 일부 원천만 고름".to_string() }},
        "sources": srcs,
    });
    wj(&dir.join("inventory.json"), &inv);
    println!("조사 기록을 합쳤어요: {}", dir.join("inventory.json").strip_prefix(root).unwrap_or(&dir.join("inventory.json")).display());
    0
}

fn record(root: &Path, dir: &Path) -> i32 {
    let path = root.join(wiki::CHANGES).join("seen.json");
    let mut ledger = rj(&path);
    if !ledger.is_object() {
        ledger = json!({});
    }
    let mut n = 0;
    for (id, r) in results(dir) {
        let seen = rj(&dir.join("scan").join(format!("{id}.seen.json")));
        for it in r["items"].as_array().into_iter().flatten() {
            let Some(rf) = it["reference"].as_str() else { continue };
            let bytes = seen["read"].as_array().and_then(|a| a.iter().find(|x| x["reference"] == rf)).map(|x| x["bytes"].clone()).unwrap_or(Value::Null);
            ledger[rf] = json!({"bytes": bytes, "classification": it["classification"], "at": wiki::today(), "quote": it["quote"].as_str().unwrap_or("").chars().take(120).collect::<String>()});
            n += 1;
        }
    }
    wj(&path, &ledger);
    println!("장부에 {n}건 기록");
    0
}

fn usage(dir: &Path, args: &[String]) -> i32 {
    let step = opt(args, "--step").unwrap_or("?");
    let line = json!({"step": step, "secs": opt(args, "--secs").and_then(|s| s.parse::<u64>().ok()), "tokens": opt(args, "--tokens").and_then(|s| s.parse::<u64>().ok()), "at": wiki::today()});
    let p = dir.join("scan").join("usage.jsonl");
    let _ = std::fs::create_dir_all(p.parent().unwrap());
    let prev = wiki::read(&p);
    let _ = std::fs::write(&p, format!("{prev}{line}\n"));
    println!("사용량 기록: {step}");
    0
}

fn candidates(dir: &Path) -> i32 {
    let mut n = 0;
    for cls in ["conflict", "ask", "new", "update", "duplicate", "same"] {
        let mut cards = vec![];
        for (id, r) in results(dir) {
            for it in r["items"].as_array().into_iter().flatten().filter(|i| i["classification"] == cls) {
                cards.push(format!("[{cls}] {id} · {} — {}", it["reference"].as_str().unwrap_or(""), it["comparison"].as_str().unwrap_or("")));
            }
        }
        if !cards.is_empty() {
            println!("## {cls} {}건", cards.len());
            for c in &cards {
                n += 1;
                println!("{n}. {c}");
            }
        }
    }
    if n == 0 {
        println!("후보 없음");
    }
    0
}

pub fn main(args: &[String]) -> i32 {
    let (root, rest) = wiki::root_and_rest(args);
    if let Some(rc) = crate::gate::enforce(&root) {
        return rc;
    }
    let (Some(step), Some(batch)) = (rest.first(), rest.get(1)) else {
        println!("{HELP}");
        return 2;
    };
    let Some(dir) = batch_dir(&root, batch) else { return 2 };
    let more = &rest[2..];
    match step.as_str() {
        "select" => select(&root, &dir, more),
        "list" => list(&root, &dir, more),
        "estimate" => estimate(&dir),
        "precheck" => precheck(&root, &dir),
        "merge" => merge(&root, &dir),
        "record" => record(&root, &dir),
        "usage" => usage(&dir, more),
        "candidates" => candidates(&dir),
        _ => {
            println!("{HELP}");
            2
        }
    }
}

pub fn inventory_main(args: &[String]) -> i32 {
    let (root, rest) = wiki::root_and_rest(args);
    if let Some(rc) = crate::gate::enforce(&root) {
        return rc;
    }
    let Some(path) = rest.iter().find(|a| !a.starts_with("--")) else {
        println!("{INVENTORY_HELP}");
        return 2;
    };
    let p = if Path::new(path).is_absolute() { PathBuf::from(path) } else { root.join(path) };
    let inv = rj(&p);
    let mut errs = vec![];
    if inv["version"] != 1 {
        errs.push("version은 1".to_string());
    }
    if inv["period"]["from"].as_str().is_none() || inv["period"]["through"].as_str().is_none() {
        errs.push("period.from · through가 필요".into());
    }
    let mut incomplete = vec![];
    let (mut apply, mut ask) = (0, 0);
    for s in inv["sources"].as_array().into_iter().flatten() {
        let id = s["id"].as_str().unwrap_or("?");
        let st = s["status"].as_str().unwrap_or("");
        if !["scanned", "partial", "unavailable", "not_applicable"].contains(&st) {
            errs.push(format!("{id}: status는 scanned · partial · unavailable · not_applicable"));
        }
        for it in s["items"].as_array().into_iter().flatten() {
            let cls = it["classification"].as_str().unwrap_or("");
            if it["status"] == "reviewed" {
                if !CLASSES.contains(&cls) {
                    errs.push(format!("{id}: classification 오류 {cls}"));
                }
                if ["new", "update", "same", "duplicate"].contains(&cls) {
                    apply += 1;
                }
                if ["conflict", "ask"].contains(&cls) {
                    ask += 1;
                }
            } else {
                incomplete.push(format!("{id}: {} 미확인", it["reference"].as_str().unwrap_or("?")));
            }
        }
        if rest.iter().any(|a| a == "--require-complete") && (st == "scanned" || st == "partial") {
            let dir = p.parent().unwrap().join("scan");
            if !dir.join(format!("{id}.seen.json")).exists() {
                incomplete.push(format!("{id}: scan/{id}.seen.json 없음(scan list)"));
            }
            if !dir.join(format!("{id}.json")).exists() {
                incomplete.push(format!("{id}: 결과 scan/{id}.json 없음"));
            }
        }
    }
    if rest.iter().any(|a| a == "--require-complete") && !p.parent().unwrap().join("scan").join("usage.jsonl").exists() {
        incomplete.push("scan/usage.jsonl 없음(scan usage)".into());
    }
    if !errs.is_empty() {
        for e in &errs {
            println!("형식 오류: {e}");
        }
        return 1;
    }
    println!("to_apply={apply} to_ask={ask}");
    if !incomplete.is_empty() {
        for i in &incomplete {
            println!("미완료: {i}");
        }
        return 2;
    }
    println!("완료: {}", inv["period"]["through"].as_str().unwrap_or(""));
    if ask > 0 {
        println!("ASK_NOW={}", ask.min(3));
    }
    0
}

/// 세션 줄에서 사람 발화 글자만 뽑는다(도구 결과 · 주입 문맥은 뺀다)
fn human_text(v: &Value) -> Option<String> {
    if v["type"] != "user" {
        return None;
    }
    let c = &v["message"]["content"];
    if let Some(s) = c.as_str() {
        return (!s.starts_with('<')).then(|| s.to_string());
    }
    let parts: Vec<String> = c.as_array()?.iter().filter(|p| p["type"] == "text").filter_map(|p| p["text"].as_str().map(String::from)).filter(|t| !t.starts_with('<')).collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

pub fn session_main(args: &[String]) -> i32 {
    let (root, rest) = wiki::root_and_rest(args);
    if let Some(id) = opt(&rest, "--list") {
        let since = opt(&rest, "--since").map(String::from).unwrap_or_else(|| default_since(&root));
        // 고정 원천, 없으면 묶음들의 후보(candidates.json)에서 찾는다
        let mut known = sources(&root);
        for e in std::fs::read_dir(root.join(wiki::CHANGES)).into_iter().flatten().flatten() {
            for c in rj(&e.path().join("scan").join("candidates.json"))["candidates"].as_array().cloned().unwrap_or_default() {
                if let (Some(i), Some(k), Some(p)) = (c["id"].as_str(), c["kind"].as_str(), c["path"].as_str()) {
                    known.push((i.into(), k.into(), p.into()));
                }
            }
        }
        let Some((_, _, path)) = known.into_iter().find(|(i, k, _)| i == id && (k == "claude" || k == "codex")) else {
            println!("세션 원천이 아님: {id}");
            return 1;
        };
        let base = PathBuf::from(wiki::expand(&path));
        for p in wiki::walk(&base).into_iter().filter(|p| p.extension().map(|e| e == "jsonl").unwrap_or(false) && mtime_since(p, &since)) {
            println!("{}", p.display());
        }
        return 0;
    }
    let Some(file) = rest.iter().find(|a| !a.starts_with("--") && a.ends_with(".jsonl")) else {
        println!("{SESSION_HELP}");
        return 2;
    };
    let start: usize = opt(&rest, "--start").and_then(|s| s.parse().ok()).unwrap_or(1);
    let end: usize = opt(&rest, "--end").and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
    let text = wiki::read(&PathBuf::from(wiki::expand(file)));
    for (i, line) in text.lines().enumerate().map(|(i, l)| (i + 1, l)).filter(|(i, _)| *i >= start && *i <= end) {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        if let Some(t) = human_text(&v) {
            let t: String = t.chars().take(800).collect();
            println!("{i}: {t}");
        }
    }
    0
}
