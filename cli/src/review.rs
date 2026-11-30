//! 질문(1.WIKI_CHANGES/questions/, review 템플릿 문서 하나 = 질문 하나)을 보여 주고, 사람의 답을 기록하고, 반영이 끝난 질문을 닫는다.
//! 이 위키는 초안 승인 단계가 없어서 질문은 충돌 · 같은 이름 · 사실 확인 · guide 확인뿐이다.
use crate::wiki::{self, mget};
use std::path::{Path, PathBuf};

pub const HELP: &str = "yw-wiki review <status|decide|apply> …
  status                         답 대기 · 보류 질문을 오래된 순으로. 물을 것이 있으면 마지막 줄 ASK_NOW=N(한 번에 3개)
  decide <id> --decision decided|deferred|dropped --quote \"<사람 말 원문>\"
                                 사람 답을 질문의 ## Decision에 기록한다. 원문 인용은 필수(모델 · 도구 출력은 근거가 아니다)
  apply <id>                     decided 질문을 닫는다: 에이전트가 답대로 위키를 고친 뒤 부르면 질문 파일을 지우고 log에 남긴다
<id>는 질문 파일 이름(확장자 없이).";

pub struct Question {
    pub id: String,
    pub path: PathBuf,
    pub kind: String,
    pub status: String,
    pub page: String,
    pub created: String,
    pub question: String,
}

pub fn load(root: &Path) -> Vec<Question> {
    let dir = root.join(wiki::QUESTIONS);
    let mut out: Vec<Question> = std::fs::read_dir(&dir)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| wiki::is_md(p) && wiki::is_plain_file(p)).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .map(|p| {
            let text = wiki::read(&p);
            let (meta, body) = wiki::frontmatter(&text);
            let meta = meta.unwrap_or_default();
            let question = section(&body, "Question");
            Question {
                id: wiki::stem(&p),
                kind: mget(&meta, "review_kind"),
                status: mget(&meta, "status"),
                page: mget(&meta, "page"),
                created: mget(&meta, "created"),
                question,
                path: p,
            }
        })
        .collect();
    out.sort_by(|a, b| (&a.created, &a.id).cmp(&(&b.created, &b.id)));
    out
}

/// `## 제목` 아래 첫 문단(주석 줄 제외)
fn section(body: &str, title: &str) -> String {
    let mut on = false;
    let mut lines = vec![];
    for l in body.lines() {
        if l.starts_with("## ") {
            if on {
                break;
            }
            on = l[3..].trim() == title;
            continue;
        }
        if on && !l.trim().is_empty() && !l.trim_start().starts_with("<!--") {
            lines.push(l.trim().to_string());
        }
    }
    lines.join(" ")
}

const ORDER: &[&str] = &["conflict", "duplicate-name", "ask", "guide-check"];

fn status(root: &Path) -> i32 {
    let mut qs: Vec<Question> = load(root).into_iter().filter(|q| q.status == "pending" || q.status == "deferred").collect();
    // 오래된 보류 · 답 대기 → 충돌 → 같은 이름 → 사실 확인 → guide 확인
    qs.sort_by_key(|q| (q.status != "deferred", ORDER.iter().position(|k| *k == q.kind).unwrap_or(9), q.created.clone()));
    if qs.is_empty() {
        println!("답 대기 질문 없음");
        return 0;
    }
    println!("답 대기 질문 {}개", qs.len());
    for (i, q) in qs.iter().enumerate() {
        let tag = if q.status == "deferred" { " (보류)" } else { "" };
        println!("{}. [{}] {}{tag} — {} {}", i + 1, q.kind, q.id, q.question, q.page);
    }
    println!("ASK_NOW={}", qs.len().min(3));
    0
}

fn find(root: &Path, id: &str) -> Option<Question> {
    load(root).into_iter().find(|q| q.id == id)
}

fn opt<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(|s| s.as_str())
}

fn decide(root: &Path, args: &[String]) -> i32 {
    let (Some(id), Some(decision), Some(quote)) = (args.first(), opt(args, "--decision"), opt(args, "--quote")) else {
        println!("{HELP}");
        return 2;
    };
    if !["decided", "deferred", "dropped"].contains(&decision) {
        println!("--decision은 decided · deferred · dropped 중 하나");
        return 2;
    }
    if quote.trim().chars().count() < 2 {
        println!("--quote에 사람이 직접 쓴 말 원문을 넣는다(비어 있으면 기록하지 않는다)");
        return 2;
    }
    let Some(q) = find(root, id) else {
        println!("질문 없음: {id}");
        return 1;
    };
    if decision == "dropped" {
        let _ = std::fs::remove_file(&q.path);
        crate::log::append(root, "review", &format!("버림 {id}"), &[format!("원문: \"{}\"", quote.trim())]);
        println!("버렸어요: {id}");
        return 0;
    }
    let text = wiki::read(&q.path);
    let today = wiki::today();
    let text = wiki::regex!(r"(?m)^status:.*$").replace(&text, format!("status: {decision}").as_str()).into_owned();
    let text = wiki::regex!(r"(?m)^updated:.*$").replace(&text, format!("updated: {today}").as_str()).into_owned();
    let entry = format!("- {today} {decision}: \"{}\"", quote.trim());
    let text = match text.find("## Decision") {
        Some(i) => {
            let end = text[i..].find('\n').map(|n| i + n + 1).unwrap_or(text.len());
            format!("{}{}\n{}", &text[..end], entry, &text[end..])
        }
        None => format!("{}\n## Decision\n\n{entry}\n", text.trim_end()),
    };
    wiki::write(&q.path, &text);
    println!("기록했어요: {id} → {decision}");
    0
}

fn apply(root: &Path, args: &[String]) -> i32 {
    let Some(id) = args.first() else {
        println!("{HELP}");
        return 2;
    };
    let Some(q) = find(root, id) else {
        println!("질문 없음: {id}");
        return 1;
    };
    if q.status != "decided" {
        println!("아직 정하지 않은 질문이에요({}): 먼저 yw-wiki review decide", q.status);
        return 1;
    }
    let decision = section(&wiki::read(&q.path), "Decision");
    let _ = std::fs::remove_file(&q.path);
    crate::log::append(root, "review", &format!("반영 {id}"), &[format!("{} {}", q.kind, q.page), format!("결정: {decision}")]);
    println!("반영하고 질문을 닫았어요: {id}");
    0
}

pub fn main(args: &[String]) -> i32 {
    let (root, rest) = wiki::root_and_rest(args);
    if let Some(rc) = crate::gate::enforce(&root) {
        return rc;
    }
    match rest.first().map(|s| s.as_str()) {
        Some("status") => status(&root),
        Some("decide") => decide(&root, &rest[1..]),
        Some("apply") => apply(&root, &rest[1..]),
        _ => {
            println!("{HELP}");
            2
        }
    }
}
