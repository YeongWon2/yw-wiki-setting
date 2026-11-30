//! 근거 대조. 페이지가 근거로 적은 로컬 원본 경로(0.RAW/… · 1.WIKI_CHANGES/… · 위키 안 파일)가 지금도 있는지 본다.
//! 없어졌으면 같은 이름 파일이 다른 곳에 있는지 찾아 옮겨짐으로 알린다. URL · 커밋 · 세션 근거는 여기서 보지 않는다.
use crate::wiki::{self, Val};
use std::collections::BTreeMap;
use std::path::Path;

pub const HELP: &str = "yw-wiki registry [위키 경로] [--source <경로>] [--page <페이지 이름>]
(인자 없음)       근거 경로가 없어진(missing) · 옮겨진(moved) 인용을 페이지별로. 있으면 종료 코드 1
--source <경로>   그 원본을 근거로 쓰는 페이지들(이미 인용됐는지 확인)
--page <이름>     그 페이지에 기대는 페이지들(링크 · related로 가리키는 페이지, 함께 고칠 것)";

/// 페이지 → 로컬 근거 경로 목록
fn citations(root: &Path) -> BTreeMap<String, Vec<String>> {
    let path_re = wiki::regex!(r"(?<![\w./-])((?:0\.RAW|1\.WIKI_CHANGES|2\.LLM_WIKI)/[^\s)\]>`'\x22|,:]+)");
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (p, _) in wiki::pages(root) {
        let text = wiki::read(&p);
        let mut refs: Vec<String> = vec![];
        if let (Some(meta), _) = wiki::frontmatter(&text) {
            if let Some(Val::L(l)) = meta.get("sources") {
                refs.extend(l.iter().filter(|s| !s.starts_with("[[") && !s.contains("://")).map(|s| s.split(" (").next().unwrap_or(s).trim().to_string()));
            }
        }
        for c in path_re.captures_iter(&wiki::strip_code(&text)).filter_map(|c| c.ok()) {
            refs.push(c[1].trim_end_matches(['.', ';']).to_string());
        }
        refs.retain(|r| r.starts_with("0.RAW/") || r.starts_with("1.WIKI_CHANGES/") || r.starts_with("2.LLM_WIKI/"));
        refs.sort();
        refs.dedup();
        if !refs.is_empty() {
            out.insert(wiki::stem(&p), refs);
        }
    }
    out
}

fn strip_line(r: &str) -> &str {
    // 경로:12-20 · 경로#절 꼴의 위치 표시는 떼고 파일만 본다
    let r = r.split('#').next().unwrap_or(r);
    match r.rsplit_once(':') {
        Some((p, tail)) if tail.chars().all(|c| c.is_ascii_digit() || c == '-') => p,
        _ => r,
    }
}

pub fn problems(root: &Path) -> Vec<String> {
    let files: Vec<(String, String)> = wiki::walk(root)
        .into_iter()
        .filter_map(|p| Some((wiki::name(&p), p.strip_prefix(root).ok()?.to_string_lossy().replace('\\', "/"))))
        .collect();
    let mut out = vec![];
    for (page, refs) in citations(root) {
        for r in refs {
            let file = strip_line(&r);
            if root.join(file).exists() || root.join(format!("{file}.md")).exists() {
                continue;
            }
            // 파일 경로로 보이는 것만 본다: 확장자가 있어야 한다(문장 속 "0.RAW/에" 같은 말은 경로가 아니다)
            let last = file.rsplit('/').next().unwrap_or("");
            let has_ext = last.rsplit_once('.').map(|(a, e)| !a.is_empty() && (1..=5).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphanumeric())).unwrap_or(false);
            if !has_ext {
                continue;
            }
            let name = Path::new(file).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            match files.iter().find(|(n, _)| *n == name) {
                Some((_, now)) => out.push(format!("moved  [[{page}]] {file} → {now}")),
                None => out.push(format!("missing  [[{page}]] {file}")),
            }
        }
    }
    out
}

pub fn main(args: &[String]) -> i32 {
    let (root, rest) = wiki::root_and_rest(args);
    if let Some(rc) = crate::gate::enforce(&root) {
        return rc;
    }
    let opt = |name: &str| rest.iter().position(|a| a == name).and_then(|i| rest.get(i + 1)).cloned();
    if let Some(src) = opt("--source") {
        let src = src.trim_start_matches("./").to_string();
        let users: Vec<String> = citations(&root).into_iter().filter(|(_, refs)| refs.iter().any(|r| strip_line(r) == src)).map(|(p, _)| format!("[[{p}]]")).collect();
        if users.is_empty() {
            println!("인용하는 페이지 없음: {src}");
        } else {
            println!("{src}를 근거로 쓰는 페이지 {}개: {}", users.len(), users.join(" · "));
        }
        return 0;
    }
    if let Some(page) = opt("--page") {
        let page = page.trim_end_matches(".md").rsplit('/').next().unwrap_or("").to_string();
        let mut deps = vec![];
        for (p, _) in wiki::pages(&root) {
            if wiki::stem(&p) == page {
                continue;
            }
            if wiki::links(&wiki::read(&p)).iter().any(|l| *l == page) {
                deps.push(format!("[[{}]]", wiki::stem(&p)));
            }
        }
        if deps.is_empty() {
            println!("기대는 페이지 없음: [[{page}]]");
        } else {
            println!("[[{page}]]에 기대는 페이지 {}개: {}", deps.len(), deps.join(" · "));
        }
        return 0;
    }
    let ps = problems(&root);
    if ps.is_empty() {
        println!("근거 경로 모두 있음");
        return 0;
    }
    for p in &ps {
        println!("{p}");
    }
    1
}
