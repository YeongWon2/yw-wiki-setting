//! 자동 정리. 기계가 가릴 수 있는 문제는 묻지 않고 고친다: 머리말 빠진 키 · 템플릿 제목 · 후보 하나뿐인 깨진 링크 · 고아 페이지 · 목차.
//! 판단이 필요한 것(후보가 둘 이상인 링크, 입구를 못 찾은 고아)은 고치지 않고 알린다. 고친 것은 log에 남긴다.
use crate::wiki::{self, mget, Val};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

pub const HELP: &str = "yw-wiki fix [위키 경로] [--dry-run]
1. 머리말: 공통 키(title · type · status · confidence · sources · related · created · updated)가 없으면 템플릿 기본값으로 채운다
2. 템플릿 제목: 그 type 템플릿의 `##` 제목이 빠졌으면 순서에 맞는 자리에 빈 절로 넣는다
3. 깨진 링크: [[이름]]의 대상이 없고 이름 · 별칭이 맞는 후보가 하나뿐이면 그 이름으로 고친다(둘 이상이면 알림)
4. 고아 페이지(목차 · 기록 말고는 들어오는 링크가 없음): scope에 맞는 입구(<회사|프로젝트> 방식 지도 · 내 방식 지도 · <분야> 지도 · general이면 wiki.toml [fix] general_entry ·
   그 프로젝트 entity)의 Connections에 링크를 더한다. 입구가 없으면 그 페이지가 가리키는 페이지(related → 본문 링크)에 되돌림 링크, 그것도 없으면 알림
5. 목차를 다시 만든다
--dry-run: 고칠 것만 보이고 쓰지 않는다.";

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

fn headings(body: &str) -> Vec<String> {
    body.lines().filter_map(|l| l.strip_prefix("## ").map(|t| t.trim().to_string())).collect()
}

fn type_of_dir(top: &str) -> Option<&'static str> {
    wiki::TYPE_DIRS.iter().find(|(_, d)| *d == top).map(|(t, _)| *t)
}

/// 머리말 블록 끝에 빠진 키를 더한다
fn fill_frontmatter(text: &str, rel: &Path, stem: &str, today: &str, fixed: &mut Vec<String>) -> String {
    let Some(rest) = text.strip_prefix("---\n") else {
        return text.to_string();
    };
    let Some(end) = rest.find("\n---") else { return text.to_string() };
    let head = &rest[..end];
    let parts = wiki::rel_parts(rel);
    let kind = parts.get(1).and_then(|t| type_of_dir(t)).unwrap_or("");
    let defaults: Vec<(&str, String)> = vec![
        ("title", format!("\"{stem}\"")),
        ("type", kind.to_string()),
        ("status", "active".into()),
        ("confidence", "medium".into()),
        ("sources", "[]".into()),
        ("related", "[]".into()),
        ("created", today.into()),
        ("updated", today.into()),
    ];
    let mut add = vec![];
    for (k, v) in defaults {
        let has = head.lines().any(|l| l.starts_with(&format!("{k}:")));
        if !has && !v.is_empty() {
            add.push(format!("{k}: {v}"));
        }
    }
    if add.is_empty() {
        return text.to_string();
    }
    fixed.push(format!("{} 머리말 채움: {}", rel.display(), add.iter().map(|a| a.split(':').next().unwrap()).collect::<Vec<_>>().join(" · ")));
    format!("---\n{}\n{}{}", head, add.join("\n"), &rest[end..])
}

/// 템플릿 제목 순서대로 빠진 `## 제목`을 넣는다
fn fill_headings(text: &str, need: &[String], rel: &Path, fixed: &mut Vec<String>) -> String {
    let have: HashSet<String> = headings(text).into_iter().collect();
    let missing: Vec<&String> = need.iter().filter(|h| !have.contains(*h)).collect();
    if missing.is_empty() {
        return text.to_string();
    }
    let mut out = text.to_string();
    for m in &missing {
        let idx = need.iter().position(|h| h == *m).unwrap();
        // 다음에 오는 템플릿 제목 중 이미 있는 것 앞에 넣는다. 없으면 끝에
        let next = need[idx + 1..].iter().find(|h| headings(&out).contains(h));
        out = match next.and_then(|n| out.find(&format!("\n## {n}"))) {
            Some(pos) => format!("{}\n\n## {m}\n{}", &out[..pos], &out[pos..]),
            None => format!("{}\n\n## {m}\n", out.trim_end()),
        };
    }
    fixed.push(format!("{} 템플릿 제목 넣음: {}", rel.display(), missing.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" · ")));
    out
}

/// 고아 페이지의 입구 후보: scope의 org:/project:/area:와 종류로 고른다
fn entry_for(meta: &wiki::Meta, kind: &str, stems: &HashSet<String>, general: Option<&str>) -> Option<String> {
    let scope: Vec<String> = match meta.get("scope") {
        Some(Val::L(l)) => l.clone(),
        Some(Val::S(s)) => vec![s.clone()],
        None => vec![],
    };
    let mut cands = vec![];
    for s in &scope {
        if let Some(org) = s.strip_prefix("org:") {
            cands.push(format!("{org} 방식 지도"));
        }
        if let Some(p) = s.strip_prefix("project:") {
            cands.push(format!("{p} 방식 지도"));
            cands.push(p.to_string());
        }
        if s.starts_with("area:") {
            cands.push("내 방식 지도".into());
        }
        if let Some(d) = s.strip_prefix("domain:") {
            cands.push(format!("{d} 지도"));
        }
        if let Some(d) = s.strip_prefix("stack:") {
            cands.push(format!("{d} 지도"));
        }
    }
    // scope: general guide의 입구는 위키마다 다르다(wiki.toml [fix] general_entry, 없으면 건너뜀)
    if let Some(g) = general.filter(|_| kind == "guide" && scope.iter().any(|s| s == "general")) {
        cands.push(g.to_string());
    }
    cands.into_iter().find(|c| stems.contains(c))
}

fn add_connection(path: &Path, link: &str, why: &str) -> bool {
    let text = wiki::read(path);
    if text.contains(&format!("[[{link}]]")) {
        return false;
    }
    let line = format!("- [[{link}]] — {why}");
    let new = match text.find("\n## Connections") {
        Some(pos) => {
            let after = pos + "\n## Connections".len();
            let end = text[after..].find("\n## ").map(|n| after + n).unwrap_or(text.len());
            let block = text[after..end].trim_end();
            format!("{}{}\n{}\n{}", &text[..after], block, line, &text[end..])
        }
        None => format!("{}\n\n## Connections\n\n{line}\n", text.trim_end()),
    };
    wiki::write(path, &new);
    true
}

pub fn run(root: &Path, dry: bool) -> (Vec<String>, Vec<String>) {
    let mut fixed = vec![];
    let mut notes = vec![];
    let today = wiki::today();
    let general = wiki::tstr(&wiki::config(root), &["fix", "general_entry"]);
    let mut templates: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for e in std::fs::read_dir(root.join("_templates")).into_iter().flatten().flatten() {
        let p = e.path();
        if wiki::is_md(&p) {
            templates.insert(wiki::stem(&p), headings(&wiki::frontmatter(&wiki::read(&p)).1));
        }
    }
    let pages: Vec<(PathBuf, PathBuf)> = wiki::pages(root).into_iter().filter(|(p, _)| wiki::is_plain_file(p)).collect();
    // 이름 · 별칭 표
    let mut stems: HashSet<String> = HashSet::new();
    let mut by_norm: BTreeMap<String, HashSet<String>> = BTreeMap::new();
    for (p, _) in &pages {
        let s = wiki::stem(p);
        by_norm.entry(norm(&s)).or_default().insert(s.clone());
        if let (Some(meta), _) = wiki::frontmatter(&wiki::read(p)) {
            if let Some(Val::L(a)) = meta.get("aliases") {
                for x in a {
                    by_norm.entry(norm(x)).or_default().insert(s.clone());
                }
            }
        }
        stems.insert(s);
    }
    let files: HashSet<String> = wiki::all_files(root).iter().map(|(p, _)| if wiki::is_md(p) { wiki::stem(p) } else { wiki::name(p) }).collect();
    // 1~3: 페이지마다
    for (p, rel) in &pages {
        let text = wiki::read(p);
        let mut new = fill_frontmatter(&text, rel, &wiki::stem(p), &today, &mut fixed);
        let kind = wiki::frontmatter(&new).0.map(|m| mget(&m, "type")).unwrap_or_default();
        if let Some(need) = templates.get(&kind) {
            new = fill_headings(&new, need, rel, &mut fixed);
        }
        for link in wiki::links(&new) {
            if files.contains(&link) {
                continue;
            }
            let cands: Vec<String> = by_norm.get(&norm(&link)).map(|s| s.iter().cloned().collect()).unwrap_or_default();
            if cands.len() == 1 {
                new = new.replace(&format!("[[{link}]]"), &format!("[[{}]]", cands[0])).replace(&format!("[[{link}|"), &format!("[[{}|", cands[0]));
                fixed.push(format!("{} 깨진 링크 [[{link}]] → [[{}]]", rel.display(), cands[0]));
            } else if cands.len() > 1 {
                notes.push(format!("{} 깨진 링크 [[{link}]] 후보 여럿({}) — 같은 이름 질문으로", rel.display(), cands.join(", ")));
            }
        }
        if new != text && !dry {
            wiki::write(p, &new);
        }
    }
    // 4: 고아 페이지(목차 · 기록 말고 들어오는 링크 없음)
    let mut incoming: HashSet<String> = HashSet::new();
    for (p, _) in &pages {
        let me = wiki::stem(p);
        for l in wiki::links(&wiki::read(p)) {
            if l != me {
                incoming.insert(l);
            }
        }
    }
    for (p, rel) in &pages {
        let stem = wiki::stem(p);
        if incoming.contains(&stem) {
            continue;
        }
        let meta = wiki::frontmatter(&wiki::read(p)).0.unwrap_or_default();
        let status = mget(&meta, "status");
        if status == "superseded" || status == "archived" {
            continue; // 대체 · 보관 페이지는 입구에서 빠져도 된다(superseded_by로 이어진다)
        }
        let kind = mget(&meta, "type");
        // 입구 지도가 없으면 이 페이지가 가리키는 페이지(related → 본문 링크 순)에 되돌림 링크를 단다
        let linked = || -> Option<String> {
            let mut cands: Vec<String> = match meta.get("related") {
                Some(Val::L(l)) => l.iter().flat_map(|x| wiki::links(x)).collect(),
                _ => vec![],
            };
            cands.extend(wiki::links(&wiki::read(p)));
            cands.into_iter().find(|c| *c != stem && stems.contains(c))
        };
        match entry_for(&meta, &kind, &stems, general.as_deref()).or_else(linked) {
            Some(entry) => {
                let target = pages.iter().find(|(q, _)| wiki::stem(q) == entry).map(|(q, _)| q.clone()).unwrap();
                if dry || add_connection(&target, &stem, "자동 연결(고아 페이지)") {
                    fixed.push(format!("{} 고아 → [[{entry}]] Connections에 링크", rel.display()));
                }
            }
            None => notes.push(format!("{} 고아 페이지 — 맞는 입구 지도를 못 찾음", rel.display())),
        }
    }
    if !dry {
        crate::index::write(root);
        if !fixed.is_empty() {
            // 기록에는 링크 표기를 쓰지 않는다(옛 이름이 log.md 안에서 깨진 링크가 된다)
            let details: Vec<String> = fixed.iter().take(30).map(|f| f.replace("[[", "「").replace("]]", "」")).collect();
            crate::log::append(root, "fix", &format!("자동 정리 {}건", fixed.len()), &details);
            crate::index::write(root);
        }
    }
    (fixed, notes)
}

pub fn main(args: &[String]) -> i32 {
    let (root, rest) = wiki::root_and_rest(args);
    if let Some(rc) = crate::gate::enforce(&root) {
        return rc;
    }
    let dry = rest.iter().any(|a| a == "--dry-run");
    let (fixed, notes) = run(&root, dry);
    println!("자동 정리 {}건 · 알림 {}건{}", fixed.len(), notes.len(), if dry { " (dry-run)" } else { "" });
    for f in &fixed {
        println!("  고침  {f}");
    }
    for n in &notes {
        println!("  알림  {n}");
    }
    0
}
