#!/bin/sh
# 세팅 점검: 임시 HOME에서 개인 위키를 새로 만들고 점검 · 업그레이드가 도는지 본다. 릴리스 태그는 이게 통과한 커밋에만 단다.
set -eu
SETTING=$(cd "$(dirname "$0")" && pwd)
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
# 이 폴더 대신 원격 없는 임시 사본으로 시험한다. 길잡이(wiki-setting)는 세팅 사본을 최신 릴리스 태그로
# checkout하므로, 이 폴더를 그대로 쓰면 작업 중인 브랜치가 옛 태그로 옮겨진다(v2.13.0 · v2.13.1이 그렇게 나갔다).
SRC="$SETTING"
git clone -q "$SRC" "$TMP/setting" && git -C "$TMP/setting" remote remove origin
cp "$SRC"/VERSION "$TMP/setting/VERSION"
# 커밋 전 변경도 시험한다 (이름에 공백이 있어도 한 줄씩)
{ git -C "$SRC" -c core.quotepath=false diff --name-only --diff-filter=d HEAD; git -C "$SRC" -c core.quotepath=false ls-files --others --exclude-standard; } |
while IFS= read -r f; do mkdir -p "$TMP/setting/$(dirname "$f")"; cp "$SRC/$f" "$TMP/setting/$f"; done
git -C "$SRC" -c core.quotepath=false diff --name-only --diff-filter=D HEAD | while IFS= read -r f; do rm -f "$TMP/setting/$f"; done   # 커밋 전 삭제도
SETTING="$TMP/setting"
# 실행 파일은 작업 폴더의 cli/를 빌드해 쓴다 (빌드 산출물은 작업 폴더 cli/target에 두어 다시 쓴다)
cargo build --quiet --release --manifest-path "$SRC/cli/Cargo.toml" || { echo "실패: cli 빌드"; exit 1; }
BIN="$SRC/cli/target/release/yw-wiki"
export PATH="$(dirname "$BIN"):$PATH" YW_NO_BUILD=1
[ "$("$BIN" --version)" = "yw-wiki $(cat "$SRC/VERSION")" ] || { echo "실패: 실행 파일 버전이 VERSION과 다름"; exit 1; }
export HOME="$TMP/home" YW_TODAY=2026-10-28 YW_NO_NETWORK=1
unset XDG_CONFIG_HOME  # 러너(ubuntu)가 실제 홈의 .config를 가리키면 임시 HOME의 Obsidian 설정을 못 본다
# Windows의 Obsidian 설정은 %APPDATA% 아래다. 시험이 실제 사용자 설정을 건드리지 않게 임시 HOME 아래로 돌린다.
case "$(uname)" in MINGW* | MSYS* | CYGWIN*) export APPDATA="$HOME/AppData/Roaming" ;; esac
mkdir -p "$HOME"
git config --global user.name check >/dev/null 2>&1 || true
git config --global user.email check@example.invalid >/dev/null 2>&1 || true
fail() { echo "실패: $1"; exit 1; }
# CLI가 내는 경로는 OS 원래 모양이다(Windows는 C:\…). Git Bash의 pwd(/c/…)와 견줄 때만 맞춘다. 맥 · 리눅스는 그대로.
native() { if command -v cygpath >/dev/null 2>&1; then cygpath -w "$1"; else printf '%s\n' "$1"; fi; }
# JSON · 설정 파일 안의 경로는 OS 모양이다. Windows는 JSON에서 \를 피하려고 C:/… 모양으로 쓴다.
jpath() { if command -v cygpath >/dev/null 2>&1; then cygpath -m "$1"; else printf '%s\n' "$1"; fi; }

for p in personal; do
  W="$TMP/$p"
  "$BIN" new --setting "$SETTING" --profile "$p" --dest "$W" >/dev/null || fail "$p 생성 직후 점검 오류"
  ls "$W"/tools/*.py >/dev/null 2>&1 && fail "$p tools/에 Python 도구가 남음"
  "$BIN" index "$W" --check >/dev/null || fail "$p index 최신 아님"
  [ -d "$W/2.LLM_WIKI/2.GUIDES" ] && grep -q "^# 내 방식 지도" "$W/2.LLM_WIKI/4.SYNTHESIS/내 방식 지도.md" || fail "$p 시드(guides 폴더 · 내 방식 지도) 없음"
  [ "$(cat "$W/CLAUDE.md")" = "@AGENTS.md" ] || fail "$p CLAUDE.md"
  grep -q "^# 설명서" "$W/설명서.md" && grep -q "^## 5. hook 규칙" "$W/아키텍처.md" || fail "$p 설명서 · 아키텍처 없음"
  grep -q "설명서.md" "$W/.wiki-setting.toml" || fail "$p 설명서가 관리 파일 목록에 없음"
  grep -q "profile:start $p" "$W/AGENTS.md" || fail "$p AGENTS.md profile 구간"
  grep -rq '{{wiki_name}}' "$W/.claude/skills" && fail "$p 스킬 이름 치환 안 됨"
  [ "$(git -C "$W" config core.hooksPath)" = ".githooks" ] || fail "$p 훅 연결"
  [ -f "$W/.claude/settings.json" ] && grep -q "yw-wiki" "$W/.claude/settings.json" || fail "$p 세션 시작 최신 확인 훅 없음"
  grep -q '"obsidian-git"' "$W/.obsidian/community-plugins.json" || fail "$p 플러그인 목록"
  for f in .obsidian/graph.json .obsidian/workspace.json .obsidian/types.json .obsidian/plugins/obsidian-git/main.js .yw-wiki/version-check; do
    git -C "$W" check-ignore -q "$f" || fail "$p gitignore가 $f를 무시하지 않음"
  done
  git -C "$W" check-ignore -q .obsidian/plugins/obsidian-git/data.json && fail "$p 플러그인 설정 data.json까지 무시함"
  [ -f "$W/.obsidian/graph.json" ] && [ -f "$W/.obsidian/plugins/obsidian-git/data.json" ] || fail "$p Obsidian 기본값 안 깔림"
  # 위키 루트에서 작업 이름이 같은 이름 폴더(1.WIKI_CHANGES/questions/)와 겹쳐도 log는 2.LLM_WIKI/log.md에 쓴다
  (cd "$W" && "$BIN" log review "폴더 이름 작업" "정함 0" >/dev/null) || fail "$p log가 작업 이름 review를 경로로 읽음"
  grep -q "review | 폴더 이름 작업" "$W/2.LLM_WIKI/log.md" || fail "$p log review 기록 없음"
  "$BIN" version "$W" --hook | grep -q "main" || fail "$p version (main 확인)"

  # 템플릿으로 만든 페이지 하나와 그걸 가리키는 페이지 하나가 통과해야 한다
  sed -e 's/{{title}}/시험 페이지/g' -e 's/{{date}}/2026-10-28/g' -e 's/^entity_kind:.*/entity_kind: org/' \
    "$W/_templates/entity.md" > "$W/2.LLM_WIKI/1.ENTITIES/1.ORGS/시험 페이지.md"
  sed -e 's/{{title}}/시험 개념/g' -e 's/{{date}}/2026-10-28/g' -e 's/^related: \[\]/related: ["[[시험 페이지]]"]/' \
    "$W/_templates/concept.md" > "$W/2.LLM_WIKI/0.CONCEPTS/시험 개념.md"
  printf '%s\n' '- [[시험 개념]] — 시험' >> "$W/2.LLM_WIKI/1.ENTITIES/1.ORGS/시험 페이지.md"
  "$BIN" index "$W" >/dev/null
  "$BIN" check "$W" >/dev/null || { "$BIN" check "$W"; fail "$p 템플릿 페이지가 점검을 통과하지 못함"; }

  # guide 하네스: 템플릿 원칙은 통과, 규칙을 어긴 판은 오류 · 경고
  G="$W/2.LLM_WIKI/2.GUIDES/시험 원칙.md"
  EV='- 2026-10-28 · 개인 프로젝트 · 통했다 — [[시험 개념]]'
  EV2='- 2026-10-28 · 학교 과제 · 통했다 — [[시험 개념]]'
  guide() { sed -e 's/{{title}}/시험 원칙/g' -e 's/{{date}}/2026-10-28/g' -e 's/^related: \[\]/related: ["[[시험 개념]]"]/' \
      -e 's/^sources: \[\]/sources: ["[[시험 개념]]"]/' -e 's/^1\. $/1. 시험 규칙을 지킨다./' \
      -e 's/^<!-- 어떻게 작업했나.*$/1. 조사하고 만들고 시험했다./' "$@" "$W/_templates/guide.md" > "$G"; }
  expect() {  # expect <ok|err|warn> <찾을 말> <설명>
    "$BIN" check "$W" > "$TMP/g"; rc=$?
    case $1 in
      ok) [ $rc = 0 ] || { cat "$TMP/g"; fail "$p guide $3"; } ;;
      err) [ $rc = 1 ] && grep -q "$2" "$TMP/g" || { cat "$TMP/g"; fail "$p guide $3"; } ;;
      warn) grep -q "경고.*$2" "$TMP/g" || { cat "$TMP/g"; fail "$p guide $3"; } ;;
    esac; }
  guide; "$BIN" index "$W" >/dev/null
  set +e
  expect ok "" "템플릿 원칙이 점검을 통과하지 못함"
  expect warn "확인하지 않은 guide 1개" "미확인 guide 수 경고 없음"
  guide -e 's/^guide_kind:.*/guide_kind: rule/'; expect err "guide_kind" "틀린 guide_kind를 못 잡음"
  guide -e 's/^scope:.*/scope: [회사]/'; expect err "scope" "틀린 scope를 못 잡음"
  guide -e 's/^1\. 시험 규칙을 지킨다\./규칙 한 줄/'; expect err "번호 목록" "번호 없는 Rules를 못 잡음"
  guide -e 's/^<!-- 적용 기록.*$/- 어제 해 봄/'; expect err "Evidence 줄 형식" "틀린 Evidence 줄을 못 잡음"
  guide -e "s/^<!-- 적용 기록.*\$/$EV/" -e 's/^maturity:.*/maturity: tested/'; expect err "tested는" "곳 하나로 tested를 못 막음"
  guide -e "s/^<!-- 적용 기록.*\$/$EV\\
$EV2/" -e 's/^maturity:.*/maturity: tested/'; expect ok "" "곳 둘인 tested가 통과하지 못함"
  guide -e 's/^maturity:.*/maturity: proven/'; expect err "proven은" "확인 없는 proven을 못 막음"
  guide -e 's/^scope:.*/scope: [area:여행]/'; expect err "내 방식" "Evidence 없는 내 방식을 못 막음"
  guide -e 's/^scope:.*/scope: [area:여행]/' -e "s/^<!-- 적용 기록.*\$/$EV/"; expect ok "" "Evidence 있는 내 방식이 통과하지 못함"
  guide -e 's/^scope:.*/scope: [org:시험회사]/'; expect err "회사 방식" "Evidence 없는 회사 방식을 못 막음"
  guide -e 's/^scope:.*/scope: [project:시험]/'; expect err "프로젝트 방식" "Evidence 없는 프로젝트 방식을 못 막음"
  guide -e 's/^scope:.*/scope: [area:일]/' -e "s/^<!-- 적용 기록.*\$/$EV/" -e 's/^1\. 조사하고 만들고 시험했다\.$//'; expect err "How it was done" "빈 작업 과정을 못 막음"
  guide -e 's/^sources: .*/sources: []/'; expect err "근거 없는 guide" "근거 없는 guide를 못 막음"
  guide -e 's/^status:.*/status: superseded/'; expect err "superseded_by" "superseded_by 없는 guide를 못 막음"
  guide -e 's/^owner_checked:.*/owner_checked: true/' -e 's/^owner_checked_on:.*/owner_checked_on: 2026-10-28/'
  expect err "confirm 기록이 없다" "log 없는 owner_checked를 못 막음"
  "$BIN" log "$W" confirm "시험 원칙" "맞다" >/dev/null; expect ok "" "confirm 뒤 owner_checked가 통과하지 못함"
  # 이름을 바꿔도 옛 이름을 별칭에 두면 확인 기록이 이어지고, 원본(0.RAW)의 옛 링크는 경고다
  OLD_G=$G; G="$W/2.LLM_WIKI/2.GUIDES/새 원칙.md"; R="$W/0.RAW/1.NOTES/옛 링크.md"; rm "$OLD_G"
  renamed() { guide -e 's/^owner_checked:.*/owner_checked: true/' -e 's/^owner_checked_on:.*/owner_checked_on: 2026-10-28/' -e 's/^title: .*/title: "새 원칙"/' -e 's/^# 시험 원칙$/# 새 원칙/' -e "s/^aliases:.*/aliases: [$1]/"; "$BIN" index "$W" >/dev/null; }
  renamed "시험"; expect err "confirm 기록이 없다" "옛 제목과 다른 별칭으로 확인 기록이 넘어감"
  renamed "시험 원칙"; expect ok "" "이름을 바꾼 guide의 확인 기록이 이어지지 않음"
  mkdir -p "$W/0.RAW/1.NOTES"; printf '[[시험 원칙]]\n' > "$R"; expect warn "옛 이름 링크" "원본의 옛 이름 링크가 경고가 아님"
  expect ok "" "원본의 옛 이름 링크가 커밋을 막음"
  rm "$R" "$G"; G=$OLD_G; guide -e 's/^owner_checked:.*/owner_checked: true/' -e 's/^owner_checked_on:.*/owner_checked_on: 2026-10-28/'; "$BIN" index "$W" >/dev/null
  guide -e 's#^- $#- https://x.atlassian.net/browse/A-1#'; expect err "두지 않는 말" "[guard] patterns(내부 링크)를 못 잡음"
  guide; cp "$G" "$W/2.LLM_WIKI/2.GUIDES/시험원칙.md"; sed -i.bak 's/^title: .*/title: "시험원칙"/' "$W/2.LLM_WIKI/2.GUIDES/시험원칙.md"
  "$BIN" index "$W" >/dev/null; expect warn "중복 후보" "이름이 거의 같은 페이지를 못 잡음"
  set -e
  rm -f "$W/2.LLM_WIKI/2.GUIDES/시험원칙.md" "$W/2.LLM_WIKI/2.GUIDES/시험원칙.md.bak"; "$BIN" index "$W" >/dev/null

  # 없는 파일 · 로컬 절대 경로 마크다운 링크는 오류
  printf '\n- [없음](../../0.RAW/없는%%20파일.md)\n' >> "$W/2.LLM_WIKI/0.CONCEPTS/시험 개념.md"
  "$BIN" check "$W" | grep -q "없는 파일 링크" || fail "$p 없는 파일 링크를 못 잡음"
  sed -i.bak '/없는%20파일.md/d' "$W/2.LLM_WIKI/0.CONCEPTS/시험 개념.md"; printf '\n- [로컬](/Users/someone/a.md)\n' >> "$W/2.LLM_WIKI/0.CONCEPTS/시험 개념.md"
  "$BIN" check "$W" | grep -q "로컬 절대 경로" || fail "$p 로컬 절대 경로 링크를 못 잡음"
  sed -i.bak '/someone/d' "$W/2.LLM_WIKI/0.CONCEPTS/시험 개념.md"; rm -f "$W/2.LLM_WIKI/0.CONCEPTS/시험 개념.md.bak"

  # 잘못된 페이지는 오류여야 한다
  printf -- '---\ntitle: 틀림\ntype: entity\n---\n\n# 틀림\n\n[[없는 문서]]\n' > "$W/2.LLM_WIKI/0.CONCEPTS/틀림.md"
  "$BIN" index "$W" >/dev/null
  "$BIN" check "$W" >/dev/null && fail "$p 잘못된 페이지를 못 잡음"
  rm "$W/2.LLM_WIKI/0.CONCEPTS/틀림.md"; "$BIN" index "$W" >/dev/null

  # 충돌 칸은 위키에 두면 오류, 1.WIKI_CHANGES/questions/ 항목은 통과(경고)
  printf '\n## Contradictions\n' >> "$W/2.LLM_WIKI/0.CONCEPTS/시험 개념.md"
  "$BIN" check "$W" >/dev/null && fail "$p 위키 안의 충돌 칸을 못 잡음"
  sed -i.bak '/^## Contradictions$/d' "$W/2.LLM_WIKI/0.CONCEPTS/시험 개념.md" && rm "$W/2.LLM_WIKI/0.CONCEPTS/시험 개념.md.bak"
  sed -e 's/{{title}}/시험 검토/g' -e 's/{{date}}/2026-10-28/g' -e 's/^review_kind:.*/review_kind: conflict/' \
    "$W/_templates/review.md" > "$W/1.WIKI_CHANGES/questions/2026-10-28 시험 검토.md"
  "$BIN" check "$W" > "$TMP/out" || { cat "$TMP/out"; fail "$p review 항목이 점검을 통과하지 못함"; }
  grep -q "질문 답 대기 1개" "$TMP/out" || fail "$p 질문 대기 경고 없음"
  [ "$(ls "$W/.claude/skills" | wc -l | tr -d ' ')" = 6 ] || fail "$p 스킬 6개 아님"
  for s in sync update ingest query review lint; do [ -f "$W/.claude/skills/yw-wiki-$s/SKILL.md" ] || fail "$p 스킬 없음: yw-wiki-$s"; done
  for r in yw-wiki-review/references/reading.md yw-wiki-review/references/workflow.md yw-wiki-update/references/forms.md yw-wiki-update/references/sources.md yw-wiki-update/references/inventory.md yw-wiki-query/references/help.md; do
    [ -f "$W/.claude/skills/$r" ] || fail "$p 스킬 참고 문서 없음: $r"
  done
  [ "$(ls "$W/.claude/agents" | wc -l | tr -d ' ')" = 4 ] || fail "$p 전용 에이전트 4개 아님"

  # 규칙 문서는 하나당 200줄 이하
  for f in "$W/AGENTS.md" "$W"/.claude/skills/*/SKILL.md "$W"/.claude/skills/*/references/*.md "$W"/.claude/agents/*.md "$W"/tools/flows/*.toml; do
    [ "$(wc -l < "$f")" -le 200 ] || fail "$p 규칙 문서 200줄 넘음: $f"
  done
  # 흐름 하네스: 검사를 통과해야 다음 단계로, optional만 건너뛴다
  flow() { "$BIN" flow "$W" "$@" > "$TMP/flow" 2>&1; }
  [ "$(ls "$W/tools/flows" | wc -l | tr -d ' ')" = 6 ] || fail "$p 흐름 6개 아님"
  flow next && fail "$p 시작 전 next가 통과"
  flow start lint && flow done || { cat "$TMP/flow"; fail "$p 흐름 start 단계"; }
  flow done && fail "$p note 없이 다음 단계로 감"
  flow done --note "오류 0" && flow done --note "없음" && flow done --note "없음" && flow done || { cat "$TMP/flow"; fail "$p lint 흐름 중간"; }
  flow done && fail "$p log 없이 log 단계 통과"
  (cd "$W" && "$BIN" log lint "흐름 시험" "고침 0" >/dev/null)
  flow done || { cat "$TMP/flow"; fail "$p log 뒤에도 log 단계 실패"; }
  flow done && fail "$p 커밋 안 했는데 push 단계 통과"
  flow skip --note "x" && fail "$p optional 아닌 단계를 건너뜀"
  flow start query && flow done && flow done --note "index" && flow done --note "페이지" && flow done --note "답" || { cat "$TMP/flow"; fail "$p query 흐름"; }
  flow done && fail "$p synthesis를 안 바꿨는데 저장 단계 통과"
  flow skip --note "한 번 묻고 끝" || fail "$p optional 단계 skip"
  grep -q "push" "$TMP/flow" || fail "$p skip 뒤 다음 단계 안내 없음"
  flow abort && [ ! -f "$W/.yw-wiki/flow.json" ] || fail "$p abort"
  git -C "$W" check-ignore -q .yw-wiki/flow.json || fail "$p 흐름 상태가 git에 올라감"

  # 업그레이드: 바뀐 게 없으면 최신, 관리 파일을 망가뜨리면 되돌리고 local 구간은 남긴다
  "$BIN" upgrade "$W" --setting "$SETTING" | grep -q "최신" || fail "$p upgrade 멱등"
  echo "# 망가뜨림" >> "$W/tools/flows/lint.toml"
  sed -i.bak 's/(없음\. 이 구간은 upgrade가 건드리지 않는다\.)/로컬 규칙 하나/' "$W/AGENTS.md" && rm "$W/AGENTS.md.bak"
  "$BIN" upgrade "$W" --setting "$SETTING" >/dev/null
  grep -q "# 망가뜨림" "$W/tools/flows/lint.toml" && fail "$p upgrade가 관리 파일을 되돌리지 않음"
  grep -q "로컬 규칙 하나" "$W/AGENTS.md" || fail "$p upgrade가 local 구간을 지움"
  grep -q "upgrade |" "$W/2.LLM_WIKI/log.md" || fail "$p upgrade 기록 없음"
  "$BIN" check "$W" >/dev/null || fail "$p upgrade 뒤 점검 오류"

  # 옛 .gitignore에 규칙이 빠지고 무시 대상이 git에 올라가 있어도 upgrade가 맞춘다
  printf '.DS_Store\n' > "$W/.gitignore"; git -C "$W" add -f .gitignore .obsidian/graph.json >/dev/null 2>&1
  "$BIN" upgrade "$W" --setting "$SETTING" >/dev/null
  git -C "$W" check-ignore -q .obsidian/graph.json || fail "$p upgrade가 .gitignore 규칙을 더하지 않음"
  git -C "$W" ls-files --error-unmatch .obsidian/graph.json >/dev/null 2>&1 && fail "$p upgrade가 무시 대상을 추적에서 빼지 않음"
  [ -f "$W/.obsidian/graph.json" ] || fail "$p upgrade가 graph.json 파일까지 지움"

  # raw 삭제는 커밋 점검에서 오류
  echo "원본" > "$W/0.RAW/2.ASSETS/a.md"
  git -C "$W" add -A >/dev/null && git -C "$W" -c core.hooksPath=/dev/null commit -qm init
  git -C "$W" rm -q "$W/0.RAW/2.ASSETS/a.md"
  (cd "$W" && "$BIN" check >/dev/null) && fail "$p raw 삭제를 못 잡음"
  git -C "$W" reset -q HEAD -- "0.RAW/2.ASSETS/a.md" && git -C "$W" checkout -q -- "0.RAW/2.ASSETS/a.md"

  # ── 파이프라인 하네스: gate는 sync 기록 전 NEXT=sync(종료 코드 6), sync 뒤 통과 ──
  rm -f "$W/.yw-wiki/last-sync.json"
  rc=0; "$BIN" gate "$W" > "$TMP/g" || rc=$?
  [ $rc = 6 ] && grep -q "^NEXT=sync$" "$TMP/g" || { cat "$TMP/g"; fail "$p gate가 기록 없을 때 NEXT=sync(6)로 멈추지 않음"; }
  rc=0; "$BIN" search "$W" 시험 > "$TMP/g" || rc=$?; [ $rc = 6 ] || fail "$p 위키 명령(search)이 gate를 지나지 않음"
  git -C "$W" add -A >/dev/null; git -C "$W" -c core.hooksPath=/dev/null commit -qm sync-before >/dev/null || true
  "$BIN" sync "$W" > "$TMP/g" || { cat "$TMP/g"; fail "$p sync 실패"; }
  "$BIN" gate "$W" | grep -q "^통과$" || fail "$p sync 뒤 gate 통과 못 함"
  echo "x" > "$W/더러움.md"; rc=0; "$BIN" sync "$W" > "$TMP/g" || rc=$?; rm -f "$W/더러움.md"
  [ $rc = 3 ] && grep -q "^NEXT=report$" "$TMP/g" || fail "$p 고친 파일이 있는데 sync가 멈추지 않음"
  "$BIN" sync "$W" >/dev/null || fail "$p sync 재실행"
  "$BIN" gate "$W" --session | grep -q '"hookEventName":"SessionStart"' || fail "$p gate --session 훅 JSON 아님"

  # ── 검색 · 근거 대조 ──
  "$BIN" search "$W" 시험 개념 | grep -q "0.CONCEPTS/시험 개념.md:" || fail "$p search가 절 범위를 못 냄"
  "$BIN" registry "$W" >/dev/null || fail "$p registry 오탐"
  "$BIN" registry "$W" --page "시험 개념" | grep -q "시험 페이지" || fail "$p registry --page가 기대는 페이지를 못 찾음"

  # ── 자동 정리: 머리말 · 템플릿 제목 · 깨진 링크(대소문자) · 고아 ──
  printf -- '---\ntitle: "고아 시험"\ntype: concept\nrelated: ["[[시험 페이지]]"]\n---\n\n# 고아 시험\n\n요약.\n\n## Key facts\n\n- [[시험 개념]]과 [[시험페이지]]\n' > "$W/2.LLM_WIKI/0.CONCEPTS/고아 시험.md"
  "$BIN" check "$W" >/dev/null && fail "$p 망가진 페이지를 점검이 못 잡음"
  "$BIN" fix "$W" > "$TMP/g"
  grep -q "머리말 채움" "$TMP/g" && grep -q "템플릿 제목 넣음" "$TMP/g" && grep -q "깨진 링크" "$TMP/g" && grep -q "고아" "$TMP/g" || { cat "$TMP/g"; fail "$p fix가 고칠 것을 다 고치지 않음"; }
  "$BIN" check "$W" > "$TMP/g" || { cat "$TMP/g"; fail "$p fix 뒤에도 점검 오류"; }
  grep -q "\[\[시험페이지\]\]" "$W/2.LLM_WIKI/log.md" && fail "$p fix 기록이 log.md에 깨진 링크를 남김"

  # ── 질문: status(ASK_NOW) · decide(원문 필수) · apply ──
  sed -e 's/{{title}}/저장 주기 충돌/g' -e 's/{{date}}/2026-10-28/g' -e 's/^review_kind:.*/review_kind: conflict/' \
    "$W/_templates/review.md" > "$W/1.WIKI_CHANGES/questions/저장 주기 충돌.md"
  "$BIN" review "$W" status | grep -q "^ASK_NOW=" || fail "$p review status가 ASK_NOW를 안 냄"
  "$BIN" review "$W" decide "저장 주기 충돌" --decision decided --quote "" >/dev/null && fail "$p 원문 없이 decide가 통과"
  "$BIN" review "$W" apply "저장 주기 충돌" >/dev/null && fail "$p 정하기 전 apply가 통과"
  "$BIN" review "$W" decide "저장 주기 충돌" --decision decided --quote "1 ①로 해" >/dev/null || fail "$p decide 실패"
  grep -q '1 ①로 해' "$W/1.WIKI_CHANGES/questions/저장 주기 충돌.md" || fail "$p decide가 원문을 안 남김"
  "$BIN" review "$W" apply "저장 주기 충돌" >/dev/null && [ ! -f "$W/1.WIKI_CHANGES/questions/저장 주기 충돌.md" ] || fail "$p apply가 질문을 안 닫음"

  # ── 조사: select · list · estimate · precheck(틀린 결과 거부) · merge · inventory(usage 없으면 미완료) ──
  B=2026-10-28-check
  { "$BIN" scan "$W" list $B || true; } | grep -q "^NEXT=report" || fail "$p 원천을 고르기 전 list가 멈추지 않음"
  # 후보 찾기: 내 커밋이 있는 저장소만 후보, 같은 origin 사본은 하나, 남의 저장소 · 위키 자신은 빠짐
  printf '\n[me]\nnames = ["me-test"]\n' >> "$W/wiki.toml"
  for r in mine other; do
    mkdir -p "$HOME/Desktop/$r" && git -C "$HOME/Desktop/$r" init -q -b main && echo x > "$HOME/Desktop/$r/a"
    git -C "$HOME/Desktop/$r" add a && git -C "$HOME/Desktop/$r" -c user.name="$([ $r = mine ] && echo me-test || echo someone)" -c user.email=t@example.invalid commit -qm c
  done
  git -C "$HOME/Desktop/mine" remote add origin https://example.invalid/mine.git
  git clone -q "$HOME/Desktop/mine" "$HOME/Desktop/mine-copy" && git -C "$HOME/Desktop/mine-copy" remote set-url origin https://example.invalid/mine.git
  out=$("$BIN" scan "$W" select $B --since 2000-01-01)
  echo "$out" | grep -q "code-mine  code  1커밋" || { echo "$out"; fail "$p 내 커밋 저장소를 후보로 못 찾음"; }
  echo "$out" | grep -q -e "code-other" -e "code-mine-copy" && { echo "$out"; fail "$p 남의 저장소 · 같은 저장소 사본이 후보에 나옴"; }
  "$BIN" scan "$W" select $B --sources nope >/dev/null && fail "$p 후보에 없는 원천을 받음"
  "$BIN" scan "$W" select $B --sources raw,code-mine >/dev/null && "$BIN" scan "$W" list $B >/dev/null && "$BIN" scan "$W" estimate $B | grep -q "예상" || fail "$p scan select · list · estimate"
  grep -q '"code-mine@' "$W/1.WIKI_CHANGES/$B/scan/code-mine.seen.json" || fail "$p 고른 저장소의 내 커밋이 읽을 목록에 없음"
  rm -rf "$HOME/Desktop/mine" "$HOME/Desktop/other" "$HOME/Desktop/mine-copy"
  # 기간 시작일의 새벽 커밋도 센다(git은 시각 없는 날짜를 "그날 지금 시각"으로 읽는다)
  mkdir -p "$HOME/Desktop/dawn" && git -C "$HOME/Desktop/dawn" init -q -b main && echo x > "$HOME/Desktop/dawn/a" && git -C "$HOME/Desktop/dawn" add a
  GIT_AUTHOR_DATE=2026-10-28T00:00:05 GIT_COMMITTER_DATE=2026-10-28T00:00:05 git -C "$HOME/Desktop/dawn" -c user.name=me-test -c user.email=t@example.invalid commit -qm c
  out=$("$BIN" scan "$W" select $B-dawn --since 2026-10-28)
  echo "$out" | grep -q "code-dawn  code  1커밋" || { echo "$out"; fail "$p 기간 시작일 새벽의 내 커밋을 못 셈"; }
  # 로컬 main이 뒤처져도 원격 기본 브랜치(origin/HEAD)에 합쳐진 내 커밋을 센다(PR로 합친 커밋은 원격에만 있다)
  mkdir -p "$HOME/upstream" && git -C "$HOME/upstream" init -q -b main && echo x > "$HOME/upstream/a" && git -C "$HOME/upstream" add a
  git -C "$HOME/upstream" -c user.name=someone -c user.email=s@example.invalid commit -qm base
  git clone -q "$HOME/upstream" "$HOME/Desktop/behind"
  echo y > "$HOME/upstream/a" && git -C "$HOME/upstream" -c user.name=me-test -c user.email=t@example.invalid commit -qam merged
  git -C "$HOME/Desktop/behind" fetch -q
  out=$("$BIN" scan "$W" select $B-behind --since 2000-01-01)
  echo "$out" | grep -q "code-behind  code  1커밋" || { echo "$out"; fail "$p 원격 기본 브랜치에 합쳐진 내 커밋을 못 셈(로컬 main만 봄)"; }
  rm -rf "$HOME/Desktop/dawn" "$HOME/Desktop/behind" "$HOME/upstream" "$W/1.WIKI_CHANGES/$B-dawn" "$W/1.WIKI_CHANGES/$B-behind"
  "$BIN" scan "$W" select $B --sources raw >/dev/null || fail "$p raw만 고르기"
  printf '{"items":[{"id":"x","reference":"/Users/a/b.md","status":"reviewed","classification":"new","comparison":"c"}]}' > "$W/1.WIKI_CHANGES/$B/scan/raw.json"
  "$BIN" scan "$W" precheck $B >/dev/null && fail "$p precheck가 로컬 절대 경로 · 빠진 항목을 못 잡음"
  python3 -c "import json,sys;s=json.load(open(sys.argv[1]));json.dump({'items':[{'id':r['id'],'reference':r['reference'],'status':'reviewed','classification':'same','comparison':'같음'} for r in s['read']]},open(sys.argv[2],'w'))" \
    "$W/1.WIKI_CHANGES/$B/scan/raw.seen.json" "$W/1.WIKI_CHANGES/$B/scan/raw.json"
  "$BIN" scan "$W" precheck $B >/dev/null || fail "$p precheck가 맞는 결과를 거부"
  "$BIN" scan "$W" merge $B >/dev/null
  rc=0; "$BIN" inventory "$W" "1.WIKI_CHANGES/$B/inventory.json" --require-complete >/dev/null || rc=$?; [ $rc = 2 ] || fail "$p usage 없는데 inventory가 완료"
  "$BIN" scan "$W" usage $B --step read --secs 1 >/dev/null
  "$BIN" inventory "$W" "1.WIKI_CHANGES/$B/inventory.json" --require-complete >/dev/null || fail "$p inventory 완료 판정"

  # ── 도구 하네스: 막을 것은 deny, 통과할 것은 조용히 ──
  WJ=$(jpath "$W")  # 훅 입력 JSON은 표준 입력이라 Git Bash가 경로를 바꿔 주지 않는다
  hk() { printf '%s' "$1" | (cd "$W" && "$BIN" hook --tool "${2:-claude}"); }
  hk "{\"hook_event_name\":\"PreToolUse\",\"tool_name\":\"Edit\",\"cwd\":\"$WJ\",\"session_id\":\"t\",\"tool_input\":{\"file_path\":\"$WJ/0.RAW/2.ASSETS/a.md\"}}" | grep -q deny || fail "$p 훅이 원본 고치기를 못 막음"
  hk "{\"hook_event_name\":\"PreToolUse\",\"tool_name\":\"Bash\",\"cwd\":\"$WJ\",\"session_id\":\"t\",\"tool_input\":{\"command\":\"git reset --hard\"}}" | grep -q deny || fail "$p 훅이 reset --hard를 못 막음"
  hk "{\"hook_event_name\":\"PreToolUse\",\"tool_name\":\"Agent\",\"cwd\":\"$WJ\",\"session_id\":\"t\",\"tool_input\":{\"subagent_type\":\"general-purpose\"}}" | grep -q deny || fail "$p 훅이 범용 에이전트를 못 막음"
  hk "{\"hook_event_name\":\"PreToolUse\",\"tool_name\":\"apply_patch\",\"cwd\":\"$WJ\",\"session_id\":\"t\",\"tool_input\":{\"command\":\"*** Update File: 2.LLM_WIKI/index.md\"}}" codex | grep -q deny || fail "$p 훅이 Codex 목차 쓰기를 못 막음"
  out=$(hk "{\"hook_event_name\":\"PreToolUse\",\"tool_name\":\"Agent\",\"cwd\":\"$WJ\",\"session_id\":\"t\",\"tool_input\":{\"subagent_type\":\"wiki-finder\"}}")
  [ -z "$out" ] || { echo "$out"; fail "$p 훅이 전용 에이전트를 막음"; }
  hk "{\"hook_event_name\":\"PostToolUseFailure\",\"tool_name\":\"Bash\",\"cwd\":\"$WJ\",\"session_id\":\"t\",\"tool_input\":{\"command\":\"yw-wiki search x\"},\"error\":\"NEXT=sync\"}" | grep -q "yw-wiki sync" || fail "$p 훅이 NEXT= 표식 규칙을 안 줌"
  # 셸 우회: 보호 경로에 쓰는 여러 꼴은 막고, 읽기 · 새 메모 · CLI는 통과
  hsh() { python3 -c 'import json,sys;print(json.dumps({"hook_event_name":"PreToolUse","tool_name":"Bash","cwd":sys.argv[1],"session_id":"t","tool_input":{"command":sys.argv[2]}}))' "$W" "$1" | (cd "$W" && "$BIN" hook --tool claude); }
  mkdir -p "$W/0.RAW/1.NOTES" && echo x > "$W/0.RAW/1.NOTES/원본.md"
  for c in "cp /tmp/x 2.LLM_WIKI/index.md" "sed -i '' s/a/b/ 2.LLM_WIKI/log.md" "echo x | tee -a 2.LLM_WIKI/log.md" "ls 2> AGENTS.md" \
    "sh -c 'rm 0.RAW/1.NOTES/원본.md'" "find 0.RAW -name '*.md' -delete" "git rm 0.RAW/1.NOTES/원본.md" "cp /tmp/x 2.llm_wiki/INDEX.md" \
    "awk '{print > \"2.LLM_WIKI/index.md\"}' /tmp/x" "sed -n 's/a/b/w 2.LLM_WIKI/log.md' /tmp/x" "perl -e 'open(F,\">_templates/guide.md\")'" "echo x > .yw-wiki/last-sync.json" \
    "python3 -c \"open('2.LLM_WIKI/index.md','w').write('x')\"" "echo \$(rm 0.RAW/1.NOTES/원본.md)" "echo \`cp /tmp/x 2.LLM_WIKI/log.md\`" \
    "git commit -anm x" "git config core.hooksPath /dev/null" "echo x > .git/hooks/pre-commit" "cp /tmp/x $(jpath "$HOME")/.local/bin/yw-wiki" "cd 0.RAW/1.NOTES && rm 원본.md" "cd 0.RAW && echo x > ../README.md" \
    "echo \$'\\''; rm 0.RAW/1.NOTES/원본.md" "cd /nonexistent; rm 0.RAW/1.NOTES/원본.md" "cd /tmp && cd - && echo x > README.md" \
    "cd \$HOME && echo x > README.md" "cd /tmp | rm 0.RAW/1.NOTES/원본.md" \
    "true || cd /tmp && echo x > README.md" "cd -P 0.RAW/1.NOTES && rm 원본.md" "cd \$D && echo x > a.md" \
    "cd \$D && sed -i '' s/a/b/ index.md" "cd \$D && sh -c 'rm a.md'" "cd \$D && git checkout ." "cd \$D && tar xf /tmp/a.tar" \
    "echo x >& 2.LLM_WIKI/index.md" "echo x >&" "git -c x=y commit -n -m z" "git -C . config core.hooksPath /dev/null"; do
    hsh "$c" | grep -q deny || fail "$p 훅이 못 막음: $c"
  done
  for c in "cat 2.LLM_WIKI/index.md | head -3" "grep -n x 0.RAW/1.NOTES/원본.md" "echo 메모 > 0.RAW/1.NOTES/새메모.md" "awk 'NR<5' 2.LLM_WIKI/index.md" "yw-wiki check" "git add -A && git commit -m x" "cd /tmp && echo x > README.md" "ls; cd /tmp && echo x > README.md" "cd \$HOME && ls -la" "cd \$HOME && git log -1" "grep -n 'a\\|b' README.md" "echo 'a; rm 0.RAW/1.NOTES/원본.md'" "python3 -c \"print(open('2.LLM_WIKI/index.md').read()[:9])\"" "git config --get user.name"; do
    out=$(hsh "$c"); [ -z "$out" ] || fail "$p 훅이 막음: $c"
  done
  # 서브에이전트: 다른 저장소 · 세션 읽기(git -C … log · blame · 2>&1)는 통과, 위키 밖 쓰기는 막힘
  hsub() { python3 -c 'import json,sys;print(json.dumps({"hook_event_name":"PreToolUse","tool_name":"Bash","cwd":sys.argv[1],"session_id":"t","agent_id":"a1","tool_input":{"command":sys.argv[2]}}))' "$W" "$1" | (cd "$W" && "$BIN" hook --tool claude); }
  for c in "git -C $TMP log --oneline -3" "git -C $TMP blame --line-porcelain a.md" "yw-wiki version 2>&1" "ls 1.WIKI_CHANGES 2>&1" "git -C $TMP merge-base --is-ancestor HEAD HEAD" \
    "git -C $TMP config --get user.name" "git -C $TMP remote -v" "echo x >&2"; do
    out=$(hsub "$c"); [ -z "$out" ] || fail "$p 서브에이전트 읽기를 막음: $c"
  done
  for c in "git log > /tmp/x.txt" "git -C /tmp/r commit -m x" "cp a /tmp/b" "git -C /tmp/r -c core.pager=x log" "ls >&/tmp/out.txt" \
    "git -C /tmp/r branch -D x" "git -C /tmp/r remote add o https://x" "git -C /tmp/r config user.name x" "git --git-dir=/tmp/r/.git log"; do
    hsub "$c" | grep -q deny || fail "$p 서브에이전트 밖 쓰기를 못 막음: $c"
  done
  [ -f "$W/.codex/hooks.json" ] && grep -q "hook --tool codex" "$W/.codex/hooks.json" || fail "$p Codex 훅 설정 없음"
  git -C "$W" check-ignore -q "1.WIKI_CHANGES/$B/inventory.json" || fail "$p 조사 묶음이 git에 올라감"
  git -C "$W" check-ignore -q "1.WIKI_CHANGES/questions/x.md" && fail "$p 질문 폴더까지 git에서 빠짐"
  # 뒤의 전역 시험이 reset --hard 하므로 이 시험이 만든 페이지를 커밋해 둔다
  git -C "$W" add -A >/dev/null; git -C "$W" -c core.hooksPath=/dev/null commit -qm checks >/dev/null || true
  echo "통과: $p"
done

# ── upgrade가 옛 배치(raw/ · wiki/ · review/)를 번호 폴더로 옮기고 경로 표기를 고친다 ──
O="$TMP/old"
"$BIN" new --setting "$SETTING" --profile personal --dest "$O" >/dev/null 2>&1
mv "$O/0.RAW/1.NOTES" "$O/0.RAW/notes" && mv "$O/0.RAW" "$O/raw" && mkdir -p "$O/review"
mv "$O/2.LLM_WIKI/4.SYNTHESIS" "$O/2.LLM_WIKI/synthesis" && mv "$O/2.LLM_WIKI/1.ENTITIES" "$O/2.LLM_WIKI/entities" && mv "$O/2.LLM_WIKI/entities/0.PEOPLE" "$O/2.LLM_WIKI/entities/people" && mv "$O/2.LLM_WIKI" "$O/wiki"
echo "원본" > "$O/raw/notes/메모.md"
printf -- '---\ntype: review\nreview_kind: stale\nstatus: pending\npage:\nfound_by: lint\ncreated: 2026-10-28\nupdated: 2026-10-28\n---\n\n# 낡음\n\n## Question\n\n낡았나\n' > "$O/review/낡음.md"
sed -i.bak 's#^sources: \[\]#sources: ["raw/notes/메모.md"]#' "$O/wiki/synthesis/내 방식 지도.md" && rm "$O/wiki/synthesis/내 방식 지도.md.bak"
"$BIN" upgrade "$O" --setting "$SETTING" --yes > "$TMP/up" || { cat "$TMP/up"; fail "옛 배치 upgrade 실패"; }
[ -d "$O/0.RAW/1.NOTES" ] && [ -d "$O/2.LLM_WIKI/4.SYNTHESIS" ] && [ -d "$O/2.LLM_WIKI/1.ENTITIES/0.PEOPLE" ] && [ ! -e "$O/wiki" ] && [ ! -e "$O/raw" ] && [ ! -e "$O/review" ] || fail "upgrade가 옛 폴더를 옮기지 않음"
grep -q "review_kind: ask" "$O/1.WIKI_CHANGES/questions/낡음.md" || fail "upgrade가 옛 질문 종류를 바꾸지 않음"
grep -q '0.RAW/1.NOTES/메모.md' "$O/2.LLM_WIKI/4.SYNTHESIS/내 방식 지도.md" || fail "upgrade가 경로 표기를 안 고침"
[ "$(cat "$O/0.RAW/1.NOTES/메모.md")" = "원본" ] || fail "upgrade가 원본을 바꿈"
"$BIN" check "$O" > "$TMP/up" || { cat "$TMP/up"; fail "옛 배치 upgrade 뒤 점검 오류"; }
echo "통과: 옛 배치 이동"
# 전역: 길잡이 스킬 설치 · 볼트 등록 · doctor (임시 HOME)
WS="$SETTING/global/wiki-vault/bin/wiki-setting"
"$BIN" setting install --from "$SETTING" >/dev/null || fail "install"
[ -f "$HOME/.claude/skills/wiki-vault/SKILL.md" ] && [ -f "$HOME/.agents/skills/wiki-vault/bin/wiki-setting" ] || fail "전역 스킬 복사 안 됨"
"$BIN" setting register "$TMP/personal" >/dev/null || fail "register"
"$BIN" setting list | grep -q "^personal.*: " || fail "list"
[ "$("$BIN" setting path personal)" = "$(native "$(cd "$TMP/personal" && pwd -P)")" ] || fail "path"
# 다음 셋은 앞의 raw 삭제 시험이 남긴 상태라 점검이 실패하므로 되돌린 뒤 본다
git -C "$TMP/personal" reset -q --hard
"$BIN" setting doctor > "$TMP/doctor" || { cat "$TMP/doctor"; fail "doctor"; }
mv "$TMP/personal" "$TMP/moved-personal"
"$BIN" setting doctor >/dev/null && fail "옮긴 볼트를 못 잡음"
mv "$TMP/moved-personal" "$TMP/personal"
# Obsidian: 위키 폴더를 옮기면 doctor --fix가 볼트 목록 · Obsidian 볼트를 따라 옮기고, 없어진 폴더 설정은 세팅 값으로
case "$(uname)" in
  Darwin) OJ="$HOME/Library/Application Support/obsidian/obsidian.json" ;;
  MINGW* | MSYS* | CYGWIN*) OJ="$APPDATA/obsidian/obsidian.json" ;;
  *) OJ="$HOME/.config/obsidian/obsidian.json" ;;
esac
mkdir -p "$(dirname "$OJ")"
P0=$(jpath "$(cd "$TMP/personal" && pwd -P)")
TJ=$(jpath "$TMP")
printf '{"vaults":{"aaaa":{"path":"%s","ts":1},"bbbb":{"path":"%s/gone","ts":1}}}' "$P0" "$TJ" > "$OJ"
"$BIN" setting obsidian | grep -q "Obsidian 맞음" || fail "obsidian 맞는 상태를 못 봄"
grep -q 'obsidian_id = "aaaa"' "$HOME/.config/wiki/vaults.toml" || fail "obsidian_id 기록 안 함"
P1="$HOME/Desktop/wiki/renamed-personal"  # doctor가 찾는 곳으로 옮기며 이름도 바꾼다
mkdir -p "$(dirname "$P1")" && mv "$TMP/personal" "$P1"
YW_OBSIDIAN_RUNNING=1 "$BIN" setting doctor --fix >/dev/null 2>&1 || true  # 켜져 있으면 ⚠라 1
grep -q "$P0" "$OJ" || fail "Obsidian이 켜져 있는데 obsidian.json을 고침"
YW_OBSIDIAN_RUNNING=0 "$BIN" setting doctor --fix > "$TMP/doctor" 2>&1 || true  # 결과는 obsidian.json으로 본다
grep -q "renamed-personal" "$OJ" || { cat "$TMP/doctor"; fail "옮긴 위키를 Obsidian 볼트가 따라가지 않음"; }
sed -i.bak 's#"0.RAW/2.ASSETS"#"첨부"#' "$P1/.obsidian/app.json" && rm "$P1/.obsidian/app.json.bak"
YW_OBSIDIAN_RUNNING=0 "$BIN" setting obsidian --fix | grep -q "attachmentFolderPath 첨부 → 0.RAW/2.ASSETS" || fail "없는 폴더 설정을 세팅 값으로 안 고침"
grep -q '"0.RAW/2.ASSETS"' "$P1/.obsidian/app.json" || fail "app.json 고침이 안 남음"
YW_OBSIDIAN_RUNNING=1 "$BIN" setting obsidian --fix --prune >/dev/null && fail "Obsidian이 켜져 있는데 지웠다고 함"
grep -q '"bbbb"' "$OJ" || fail "Obsidian이 켜져 있는데 obsidian.json을 고침"
YW_OBSIDIAN_RUNNING=1 "$BIN" setting obsidian --fix --prune --restart > "$TMP/obs" || { cat "$TMP/obs"; fail "--restart 실패"; }
grep -q "껐다가 다시 켬" "$TMP/obs" || fail "--restart가 Obsidian을 끄고 다시 켜지 않음"
grep -q '"bbbb"' "$OJ" && fail "--prune이 폴더 없는 볼트를 안 지움"
mv "$P1" "$TMP/personal" && "$BIN" setting register "$TMP/personal" >/dev/null
# 상위 폴더 볼트: Obsidian은 위키를 품은 폴더를 열고, 그 폴더와 위키 이름이 함께 바뀌어도 따라간다
mkdir -p "$TMP/hub" && mv "$TMP/personal" "$TMP/hub/w" && "$BIN" setting register "$TMP/hub/w" >/dev/null
printf '{"vaults":{"cccc":{"path":"%s/hub","ts":1}}}' "$TJ" > "$OJ"
"$BIN" setting obsidian | grep -q "상위 폴더 볼트" || fail "상위 폴더 볼트를 못 봄"
grep -q 'obsidian_depth = 1' "$HOME/.config/wiki/vaults.toml" || fail "상위 폴더 볼트 단계를 기록 안 함"
mv "$TMP/hub" "$TMP/hub2" && mv "$TMP/hub2/w" "$TMP/hub2/w2" && "$BIN" setting register "$TMP/hub2/w2" >/dev/null
grep -q 'previous_path' "$HOME/.config/wiki/vaults.toml" || fail "다시 등록할 때 이전 경로를 안 남김"
YW_OBSIDIAN_RUNNING=0 "$BIN" setting obsidian --fix > "$TMP/obs" || { cat "$TMP/obs"; fail "상위 폴더 볼트 옮기기 실패"; }
grep -q 'hub2"' "$OJ" || { cat "$TMP/obs"; fail "상위 폴더 볼트가 바뀐 폴더를 따라가지 않음"; }
grep -q 'previous_path' "$HOME/.config/wiki/vaults.toml" && fail "옮긴 뒤 이전 경로가 남음"
mv "$TMP/hub2/w2" "$TMP/personal" && "$BIN" setting register "$TMP/personal" >/dev/null
echo "0.0.1" > "$HOME/.claude/skills/wiki-vault/VERSION"
"$BIN" setting check >/dev/null 2>&1 || true  # 오프라인 시험이라 ⚠(1)가 정상
[ "$(cat "$HOME/.claude/skills/wiki-vault/VERSION")" = "$(cat "$SETTING/VERSION")" ] || fail "check가 낡은 전역 스킬을 다시 깔지 않음"
# 버전은 내리지 않는다: 위키가 세팅보다 새것이면 그대로
sed -i.bak 's/^version = .*/version = "99.0.0"/' "$TMP/personal/.wiki-setting.toml" && rm "$TMP/personal/.wiki-setting.toml.bak"
"$BIN" setting check --vault "$TMP/personal" >/dev/null 2>&1 || true
grep -q '^version = "99.0.0"' "$TMP/personal/.wiki-setting.toml" || fail "check가 위키 세팅 버전을 내림"
# work 프로필은 없앴다 (2026-10-29): 만들 수 없어야 한다
"$BIN" new --setting "$SETTING" --profile work --dest "$TMP/work" >/dev/null 2>&1 && fail "없앤 work 프로필로 위키가 만들어짐"
"$BIN" setting target company >/dev/null 2>&1 && fail "없앤 target 명령이 돎"
# 길잡이 실행기(bin/wiki-setting)는 셸로도, 옛 실행기처럼 python으로 불려도 yw-wiki setting으로 넘긴다
sh "$HOME/.claude/skills/wiki-vault/bin/wiki-setting" list | grep -q "^personal" || fail "길잡이 실행기(sh)"
PYX=$(command -v python3.14 || command -v python3 || true)
[ -z "$PYX" ] || "$PYX" "$HOME/.claude/skills/wiki-vault/bin/wiki-setting" list | grep -q "^personal" || fail "길잡이 실행기(python으로 불림)"
echo "통과: 전역"
echo "check.sh 통과"
