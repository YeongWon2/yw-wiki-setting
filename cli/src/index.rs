//! 2.LLM_WIKI/index.md를 frontmatter로 다시 만든다. 손으로 고치지 않는다.
//! 종류 폴더(type) 순서대로 묶고, 각 묶음 안에서 active를 먼저, archived · superseded를 뒤에 싣는다.
//! 끝에 페이지 머리말 `answers`를 모은 "질문으로 찾기"를 둔다(질문 → 답을 담은 페이지).
use crate::wiki::{self, mget, Val};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const HELP: &str = "yw-wiki index [위키 경로] [--check]   2.LLM_WIKI/index.md를 다시 만든다 (--check: 최신이 아니면 종료 코드 1)";

/// 종류 폴더 → 구획 제목 (번호 순서가 곧 목차 순서)
const SECTIONS: &[(&str, &str)] = &[
    ("0.CONCEPTS", "Concepts"), ("1.ENTITIES", "Entities"), ("2.GUIDES", "Guides"), ("3.SOURCES", "Sources"),
    ("4.SYNTHESIS", "Synthesis"), ("5.DECISIONS", "Decisions"), ("6.CAREER", "Career"),
];

struct Entry {
    active: bool,
    line: String,
    answers: Vec<String>,
}

fn entry(path: &Path) -> Entry {
    let (meta, body) = wiki::frontmatter(&wiki::read(path));
    let meta = meta.unwrap_or_default();
    let desc = match meta.get("description") {
        Some(v) if v.truthy() => v.text(),
        _ => wiki::summary(&body),
    };
    let status = mget(&meta, "status");
    let active = status.is_empty() || status == "active";
    let tag = if active { String::new() } else { format!(" `{status}`") };
    let tail = if desc.is_empty() { String::new() } else { format!(" — {desc}") };
    let answers = match meta.get("answers") {
        Some(Val::L(l)) => l.iter().filter(|q| !q.trim().is_empty()).cloned().collect(),
        Some(Val::S(s)) if !s.trim().is_empty() => vec![s.clone()],
        _ => vec![],
    };
    Entry { active, line: format!("- [[{}]]{tag}{tail}", wiki::stem(path)), answers }
}

pub fn render(root: &Path) -> String {
    let conf = wiki::config(root);
    let mut groups: BTreeMap<(String, String), Vec<Entry>> = BTreeMap::new();
    let mut questions: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (path, rel) in wiki::pages(root) {
        let parts = wiki::rel_parts(&rel);
        let top = if parts.len() > 2 { parts[1].clone() } else { "(기타)".to_string() };
        let sub = if top == "1.ENTITIES" && parts.len() > 3 { parts[2].clone() } else { String::new() };
        let e = entry(&path);
        if e.active {
            for q in &e.answers {
                questions.entry(q.trim().to_string()).or_default().insert(wiki::stem(&path));
            }
        }
        groups.entry((top, sub)).or_default().push(e);
    }
    let total: usize = groups.values().map(|v| v.len()).sum();
    let name = wiki::tstr(&conf, &["wiki", "name"]).unwrap_or_else(|| wiki::name(root));
    let desc = wiki::tstr(&conf, &["wiki", "description"]).unwrap_or_default();
    let mut out: Vec<String> = vec![
        "---".into(), "title: index".into(), "type: index".into(), "---".into(), "".into(),
        format!("# {name} 목차"), "".into(),
        format!("{desc}. 페이지 {total}개. `yw-wiki index`가 만든다 — 손으로 고치지 않는다."), "".into(),
        "작업 기록은 [[log]].".into(), "".into(),
    ];
    let known: BTreeSet<&str> = SECTIONS.iter().map(|(t, _)| *t).collect();
    let mut order: Vec<(String, String)> = SECTIONS.iter().map(|(t, n)| (t.to_string(), n.to_string())).collect();
    let others: BTreeSet<String> = groups.keys().map(|(t, _)| t.clone()).filter(|t| !known.contains(t.as_str())).collect();
    order.extend(others.into_iter().map(|t| (t.clone(), t)));
    for (top, title) in order {
        let subs: BTreeSet<String> = groups.keys().filter(|(t, _)| *t == top).map(|(_, s)| s.clone()).collect();
        for sub in subs {
            let items = &groups[&(top.clone(), sub.clone())];
            let label = sub.split_once('.').map(|(_, n)| n.to_lowercase()).unwrap_or_else(|| sub.clone());
            out.push(format!("## {title}") + &if sub.is_empty() { String::new() } else { format!(" — {label}") });
            out.push(String::new());
            let mut live: Vec<String> = items.iter().filter(|x| x.active).map(|x| x.line.clone()).collect();
            live.sort();
            out.extend(live);
            let mut done: Vec<String> = items.iter().filter(|x| !x.active).map(|x| x.line.clone()).collect();
            done.sort();
            if !done.is_empty() {
                out.extend(["".to_string(), "보관 · 대체됨:".to_string(), "".to_string()]);
                out.extend(done);
            }
            out.push(String::new());
        }
    }
    if !questions.is_empty() {
        out.push("## 질문으로 찾기".into());
        out.push(String::new());
        for (q, pages) in &questions {
            let links: Vec<String> = pages.iter().map(|p| format!("[[{p}]]")).collect();
            out.push(format!("- {q} → {}", links.join(" · ")));
        }
        out.push(String::new());
    }
    out.join("\n").trim_end().to_string() + "\n"
}

/// 다시 만들고 요약 한 줄
pub fn write(root: &Path) -> String {
    let text = render(root);
    wiki::write(&wiki::index_path(root), &text);
    format!("{}/index.md: {}개 페이지", wiki::WIKI, text.matches("\n- [[").count())
}

pub fn main(args: &[String]) -> i32 {
    let (root, rest) = wiki::root_and_rest(args);
    let target = wiki::index_path(&root);
    if rest.iter().any(|a| a == "--check") {
        if !target.exists() || wiki::read(&target) != render(&root) {
            println!("{}/index.md가 최신이 아니다 — yw-wiki index", wiki::WIKI);
            return 1;
        }
        return 0;
    }
    println!("{}", write(&root));
    0
}
