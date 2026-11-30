//! 위키 검색. 2.LLM_WIKI 페이지를 `##` 절 단위로 나눠 검색어가 많이 맞는 절부터 `경로:시작-끝`으로 돌려준다.
//! 제목 · 별칭 · answers · description에 맞으면 가중치를 더 준다. 원본(0.RAW)은 확정 지식이 아니라 기본으로 찾지 않는다.
use crate::wiki::{self, mget, Val};
use std::path::Path;

pub const HELP: &str = "yw-wiki search [위키 경로] [--top N] [--raw] <검색어> [<검색어> …]
2.LLM_WIKI의 절(## 제목 아래)마다 검색어가 맞은 수로 점수를 매겨 높은 순으로 `경로:시작-끝 · 절 제목 · 점수`를 낸다.
제목 · 별칭 · answers · description에 맞으면 가중치. superseded · archived 페이지는 뒤로 미룬다.
--raw: 날짜 질문처럼 원본 일지까지 찾아야 할 때만 0.RAW도 함께 찾는다. --top 기본 10.";

struct Hit {
    score: i64,
    line: String,
}

fn norm(s: &str) -> String {
    s.to_lowercase()
}

fn count(hay: &str, terms: &[String]) -> i64 {
    terms.iter().map(|t| hay.matches(t.as_str()).count() as i64).sum()
}

fn search_file(root: &Path, path: &Path, terms: &[String], hits: &mut Vec<Hit>) {
    let text = wiki::read(path);
    let (meta, _) = wiki::frontmatter(&text);
    let meta = meta.unwrap_or_default();
    let rel = path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/");
    let mut head = norm(&wiki::stem(path));
    for key in ["aliases", "answers", "description", "tags"] {
        match meta.get(key) {
            Some(Val::L(l)) => head.push_str(&norm(&l.join(" "))),
            Some(Val::S(s)) => head.push_str(&norm(s)),
            None => {}
        }
    }
    let bonus = count(&head, terms) * 5;
    let status = mget(&meta, "status");
    let penalty = if status == "superseded" || status == "archived" { 3 } else { 0 };
    // 절 경계: ## 줄. 머리말과 첫 절 전은 "(요약)"
    let lines: Vec<&str> = text.lines().collect();
    let mut starts: Vec<(usize, String)> = vec![(1, "(요약)".into())];
    for (i, l) in lines.iter().enumerate() {
        if let Some(t) = l.strip_prefix("## ") {
            starts.push((i + 1, t.trim().to_string()));
        }
    }
    for (k, (start, title)) in starts.iter().enumerate() {
        let end = starts.get(k + 1).map(|(s, _)| s - 1).unwrap_or(lines.len());
        let body = norm(&lines[start - 1..end.max(*start - 1)].join("\n"));
        let n = count(&body, terms) + count(&norm(title), terms) * 2;
        if n == 0 && bonus == 0 {
            continue;
        }
        let score = n * 2 + if k == 0 { bonus } else { bonus / 2 } - penalty;
        if score <= 0 {
            continue;
        }
        let tag = if status.is_empty() || status == "active" { String::new() } else { format!(" `{status}`") };
        hits.push(Hit { score, line: format!("{rel}:{start}-{end} · {title}{tag} · {score}") });
    }
}

pub fn run(root: &Path, terms: &[String], top: usize, raw: bool) -> Vec<String> {
    let terms: Vec<String> = terms.iter().flat_map(|t| t.split_whitespace().map(norm).collect::<Vec<_>>()).filter(|t| !t.is_empty()).collect();
    let mut hits = vec![];
    for (p, _) in wiki::pages(root) {
        search_file(root, &p, &terms, &mut hits);
    }
    if raw {
        for p in wiki::walk(&root.join(wiki::RAW)).into_iter().filter(|p| wiki::is_md(p)) {
            search_file(root, &p, &terms, &mut hits);
        }
    }
    hits.sort_by(|a, b| b.score.cmp(&a.score).then(a.line.cmp(&b.line)));
    hits.into_iter().take(top).map(|h| h.line).collect()
}

pub fn main(args: &[String]) -> i32 {
    let (root, rest) = wiki::root_and_rest(args);
    if let Some(rc) = crate::gate::enforce(&root) {
        return rc;
    }
    let mut top = 10;
    let mut raw = false;
    let mut terms = vec![];
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--top" => {
                top = rest.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(10);
                i += 1;
            }
            "--raw" => raw = true,
            t => terms.push(t.to_string()),
        }
        i += 1;
    }
    if terms.is_empty() {
        println!("{HELP}");
        return 2;
    }
    let out = run(&root, &terms, top, raw);
    if out.is_empty() {
        println!("찾지 못함: {}", terms.join(" · "));
        return 1;
    }
    for l in out {
        println!("{l}");
    }
    0
}
