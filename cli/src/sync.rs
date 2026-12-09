//! 동기화: main · 원격 main · 세팅 최신 릴리스 · Obsidian 플러그인을 맞추고, 합쳐진 브랜치를 지우고,
//! 할 일(반영 안 된 원본 · 답 대기 질문 · 점검 결과)을 알린다. 위키 내용은 쓰지 않는다. 끝나면 gate가 읽는 기록을 남긴다.
use crate::wiki;
use std::path::Path;

pub const HELP: &str = "yw-wiki sync [위키 경로]
1. 고친 파일 · 진행 중 rebase가 있으면 멈춘다(종료 코드 3). 지우거나 stash하지 않는다.
2. main으로 돌아와(고친 파일이 없을 때만) 원격 main을 받고 앞선 커밋은 push한다(force 없음). 세팅 새 릴리스 · 플러그인을 맞춘다.
3. main에 합쳐진 로컬 브랜치를 지운다. 합쳐지지 않은 것은 남기고 알린다.
4. 할 일을 알린다: 반영 안 된 원본 N개, 답 대기 질문(ASK_NOW=N), 점검 오류 · 경고.
종료 코드: 0 모두 최신 · 3 멈춘 저장소(안내대로 정리 뒤 다시). 끝나면 .yw-wiki/last-sync.json을 남겨 gate가 통과시킨다.";

/// 원본(0.RAW) 중 어느 페이지의 근거로도 쓰이지 않은 파일
pub fn unreferenced_raw(root: &Path) -> Vec<String> {
    let raw = root.join(wiki::RAW);
    if !raw.exists() {
        return vec![];
    }
    let mut cited = String::new();
    for (p, _) in wiki::pages(root) {
        cited.push_str(&wiki::read(&p));
    }
    wiki::walk(&raw)
        .into_iter()
        .filter(|p| wiki::is_md(p) && wiki::name(p) != "README.md")
        .filter_map(|p| {
            let rel = p.strip_prefix(root).ok()?.to_string_lossy().replace('\\', "/");
            let stem = wiki::stem(&p);
            (!cited.contains(&rel) && !cited.contains(&format!("[[{stem}]]")) && !cited.contains(&format!("[[{stem}|"))).then_some(rel)
        })
        .collect()
}

pub fn pending_questions(root: &Path) -> usize {
    crate::review::load(root).iter().filter(|q| q.status == "pending" || q.status == "deferred").count()
}

/// (출력 줄, 종료 코드). 첫 줄이 요약이다
pub fn run(root: &Path) -> (Vec<String>, i32) {
    let mut lines = vec![];
    if root.join(".git").exists() {
        let dirty = wiki::out(&wiki::git(root, &["status", "--porcelain"]));
        let rebasing = root.join(".git").join("rebase-merge").exists() || root.join(".git").join("rebase-apply").exists();
        if !dirty.trim().is_empty() || rebasing {
            let files: Vec<&str> = dirty.lines().take(10).collect();
            lines.push("멈춤: 고친 파일이 있거나 rebase가 진행 중이라 동기화하지 않았어요".to_string());
            lines.extend(files.iter().map(|f| format!("  {f}")));
            lines.push("NEXT=report".into());
            crate::gate::record_sync(root, 3);
            return (lines, 3);
        }
        let branch = wiki::out(&wiki::git(root, &["branch", "--show-current"])).trim().to_string();
        if branch != "main" && !wiki::git(root, &["switch", "-q", "main"]).status.success() {
            lines.push(format!("멈춤: main으로 돌아가지 못했어요(지금 {branch})"));
            lines.push("NEXT=report".into());
            crate::gate::record_sync(root, 3);
            return (lines, 3);
        }
    }
    // git 문제(브랜치 · 뒤처짐 · 충돌)만 멈춘다. 세팅 · 플러그인 확인 실패(오프라인 등)는 알리고 다음 sync가 다시 시도한다
    let (summary, git_bad, _other) = crate::version::run_detail(root, true);
    lines.push(summary);
    let code = if git_bad { 3 } else { 0 };
    // 합쳐진 로컬 브랜치 정리(합쳐지지 않은 것은 남긴다)
    if root.join(".git").exists() {
        let merged = wiki::out(&wiki::git(root, &["branch", "--merged", "main", "--format=%(refname:short)"]));
        for b in merged.lines().map(str::trim).filter(|b| !b.is_empty() && *b != "main") {
            if wiki::git(root, &["branch", "-d", b]).status.success() {
                lines.push(format!("합쳐진 브랜치 {b}를 지웠어요"));
            }
        }
        let rest = wiki::out(&wiki::git(root, &["branch", "--format=%(refname:short)"]));
        for b in rest.lines().map(str::trim).filter(|b| !b.is_empty() && *b != "main") {
            lines.push(format!("main에 합쳐지지 않은 브랜치 {b}는 남겼어요"));
        }
    }
    let raw = unreferenced_raw(root);
    if !raw.is_empty() {
        lines.push(format!("반영 안 된 원본 {}개(넣으라고 할 때만 넣음): {}", raw.len(), raw.iter().take(5).cloned().collect::<Vec<_>>().join(", ")));
    }
    // 점검 오류는 멈춤이 아니라 알림이다(위키 작업 끝 단계의 fix · check가 고친다)
    let (check_lines, _) = crate::check::run(root);
    if let Some(last) = check_lines.last() {
        lines.push(format!("점검: {last}"));
    }
    let q = pending_questions(root);
    if q > 0 {
        lines.push(format!("답 대기 질문 {q}개"));
        lines.push(format!("ASK_NOW={q}"));
    }
    crate::gate::record_sync(root, code);
    if code == 0 && lines.len() == 1 {
        lines[0] = format!("{} — 모두 최신이에요", lines[0]);
    }
    (lines, code)
}

pub fn main(args: &[String]) -> i32 {
    let (root, _) = wiki::root_and_rest(args);
    if crate::gate::session_running(&root) {
        println!("멈춤: 세션 시작 동기화가 진행 중이에요");
        println!("NEXT=wait");
        return crate::gate::STOP;
    }
    let (lines, code) = run(&root);
    for l in lines {
        println!("{l}");
    }
    code
}
