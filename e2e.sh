#!/bin/sh
# 시나리오 시험: 실제 위키의 임시 복사본으로 사용 흐름을 처음부터 끝까지 돌린다. 실제 위키 · 원격은 건드리지 않는다.
#   sh e2e.sh <개인 위키>
# 보는 것: 세션 훅 → 갱신 → 업데이트(새 원본 → source · index · log → 커밋 훅) → 충돌 → review → 리뷰 반영 →
#          lint(망가뜨린 것을 잡음) → 짧은 PATH(Obsidian)에서 커밋 → 원격이 앞섰을 때 자동으로 받기 → main이 아니면 경고
set -eu
PERSONAL=$(cd "$1" && pwd)
SETTING=$(cd "$(dirname "$0")" && pwd)
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
export YW_TODAY=$(date +%F)
cargo build --quiet --release --manifest-path "$SETTING/cli/Cargo.toml" || { echo "실패: cli 빌드"; exit 1; }
BUILT="$SETTING/cli/target/release/yw-wiki"
export YW_NO_BUILD=1
fail() { echo "실패: $1"; exit 1; }
ok() { echo "통과: $1"; }

# 임시 HOME: 시험할 세팅(이 폴더의 지금 커밋)을 원격 없는 사본으로 두고, 그 사본에서 전역 스킬을 깐다.
# 실제 ~/.claude · ~/.config/wiki · 세팅 사본은 건드리지 않는다. 플러그인 캐시만 복사해 다시 받지 않는다.
REAL_HOME=$HOME
export HOME="$TMP/home"; mkdir -p "$HOME/.cache"
cp -R "$REAL_HOME/.cache/yw-wiki" "$HOME/.cache/" 2>/dev/null || true
git clone -q "$SETTING" "$TMP/setting" && git -C "$TMP/setting" remote remove origin
cp "$SETTING"/VERSION "$TMP/setting/VERSION"
# 커밋 전 변경 · 삭제도 시험한다 (이름에 공백이 있어도 한 줄씩)
{ git -C "$SETTING" -c core.quotepath=false diff --name-only --diff-filter=d HEAD; git -C "$SETTING" -c core.quotepath=false ls-files --others --exclude-standard; } |
while IFS= read -r f; do mkdir -p "$TMP/setting/$(dirname "$f")"; cp "$SETTING/$f" "$TMP/setting/$f"; done
git -C "$SETTING" -c core.quotepath=false diff --name-only --diff-filter=D HEAD | while IFS= read -r f; do rm -f "$TMP/setting/$f"; done
# install.sh가 하는 것처럼 실행 파일을 ~/.local/bin에 두고 길잡이를 깐다
mkdir -p "$HOME/.local/bin" && cp "$BUILT" "$HOME/.local/bin/yw-wiki"
BIN="$HOME/.local/bin/yw-wiki"; export PATH="$HOME/.local/bin:$PATH"
"$BIN" setting install --from "$TMP/setting" >/dev/null
printf 'version = 1\ndefault = "personal"\n\n[setting]\npath = "%s"\n' "$TMP/setting" > "$HOME/.config/wiki/vaults.toml"
WS="$HOME/.claude/skills/wiki-vault/bin/wiki-setting"

for src in "$PERSONAL"; do
  name=$(basename "$src")
  # 원격 흉내: bare 저장소 하나와 복사본 둘(A: 내 PC, B: 다른 기기)
  git clone -q --bare "$src" "$TMP/$name.git"
  A="$TMP/$name-A"; B="$TMP/$name-B"
  # 원격 main = 지금 보는 커밋 (병합 전 브랜치도 병합 뒤 모습으로 시험).
  # bare 저장소는 직접 만지지 않고(safe.bareRepository=explicit에서 막힘) 복사본으로 받아 push한다
  git clone -q "$TMP/$name.git" "$A"
  git -C "$A" push -q -f origin "$(git -C "$src" rev-parse HEAD):refs/heads/main"
  git -C "$A" fetch -q origin && git -C "$A" checkout -q -B main origin/main
  git clone -q -b main "$TMP/$name.git" "$B"
  sh "$WS" register "$A" >/dev/null
  for W in "$A" "$B"; do
    git -C "$W" checkout -q main 2>/dev/null || git -C "$W" checkout -q -b main
    git -C "$W" config core.hooksPath .githooks; git -C "$W" config user.name e2e; git -C "$W" config user.email e2e@example.invalid
    cp -R "$src/.obsidian/plugins" "$W/.obsidian/" 2>/dev/null || true
  done

  # 0. 시험할 세팅(이 폴더)으로 올린다: A에서 upgrade · 커밋 · push, B는 받는다
  "$BIN" upgrade "$A" --yes --setting "$TMP/setting" >/dev/null
  ls "$A"/tools/*.py >/dev/null 2>&1 && fail "$name upgrade 뒤 Python 도구가 남음"
  git -C "$A" add -A && { git -C "$A" diff --cached --quiet || git -C "$A" commit -qm "e2e: 시험할 세팅으로 upgrade"; }
  git -C "$A" push -q origin main && git -C "$B" pull -q --rebase origin main

  # 1. 세션 시작 훅 (.claude/settings.json의 명령 그대로)
  CMD=$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["hooks"]["SessionStart"][0]["hooks"][0]["command"])' "$A/.claude/settings.json")
  OUT=$(CLAUDE_PROJECT_DIR="$A" sh -c "$CMD" </dev/null)
  echo "$OUT" | grep -q "main" || fail "$name 세션 훅: $OUT"
  ok "$name 세션 훅 — $OUT"

  # 2. 업데이트: 새 원본 → source 페이지 → index · log → 커밋(훅이 점검)
  RAW=0.RAW/1.NOTES
  mkdir -p "$A/$RAW"
  printf -- '---\ntype: note\ndate: %s\n---\n\n# e2e 시험 메모\n\n시험 사실: 시나리오 시험이 돈다.\n' "$YW_TODAY" > "$A/$RAW/$YW_TODAY e2e 시험.md"
  sed -e "s/{{title}}/e2e 시험/g" -e "s/{{date}}/$YW_TODAY/g" -e 's/^source_kind:.*/source_kind: doc/' \
      -e "s#^sources: \[\]#sources: [\"$RAW/$YW_TODAY e2e 시험.md\"]#" -e 's/^related: \[\]/related: ["[[황영원]]"]/' \
      "$A/_templates/source.md" > "$A/2.LLM_WIKI/3.SOURCES/e2e 시험.md"
  "$BIN" index "$A" >/dev/null
  "$BIN" log "$A" update "e2e 시험" "source 1" >/dev/null
  git -C "$A" add -A
  git -C "$A" commit -qm "e2e: 업데이트" || fail "$name 업데이트 커밋이 점검 훅에 막힘"
  grep -q "\[\[e2e 시험\]\]" "$A/2.LLM_WIKI/index.md" || fail "$name index에 새 source 없음"
  ok "$name 업데이트 → source · index · log · 커밋 훅"

  # 3. 충돌은 위키에 못 쓴다 → 1.WIKI_CHANGES/questions/로 → 리뷰로 정하고 반영 → 항목 지움
  printf '\n## Contradictions\n\n- 다른 내용\n' >> "$A/2.LLM_WIKI/3.SOURCES/e2e 시험.md"
  git -C "$A" add -A
  git -C "$A" commit -qm "e2e: 충돌을 위키에" 2>/dev/null && fail "$name 위키 안 충돌 칸이 커밋됨"
  git -C "$A" reset -q --hard HEAD
  mkdir -p "$A/1.WIKI_CHANGES/questions"  # 질문이 없는 위키는 git에 빈 폴더가 없다
  sed -e "s/{{title}}/e2e 충돌/g" -e "s/{{date}}/$YW_TODAY/g" -e 's/^review_kind:.*/review_kind: conflict/' \
      -e 's/^page:.*/page: "[[e2e 시험]]"/' -e 's/^found_by:.*/found_by: update/' "$A/_templates/review.md" > "$A/1.WIKI_CHANGES/questions/$YW_TODAY e2e 충돌.md"
  git -C "$A" add -A && git -C "$A" commit -qm "e2e: review 항목" || fail "$name review 항목 커밋 실패"
  "$BIN" check "$A" | grep -q "질문 답 대기" || fail "$name 질문 대기 경고 없음"
  sed -i.bak 's/^- 시험 사실.*//' "$A/2.LLM_WIKI/3.SOURCES/e2e 시험.md" && rm "$A/2.LLM_WIKI/3.SOURCES/e2e 시험.md.bak"
  git -C "$A" rm -q "1.WIKI_CHANGES/questions/$YW_TODAY e2e 충돌.md"
  "$BIN" log "$A" review "e2e 충돌" "정함 1" >/dev/null
  git -C "$A" add -A && git -C "$A" commit -qm "e2e: 리뷰 반영" || fail "$name 리뷰 반영 커밋 실패"
  ok "$name 충돌 → 1.WIKI_CHANGES/questions/ → 리뷰 반영"

  # 4. lint: 깨진 링크 · 낡은 index는 커밋을 막는다
  printf '\n- [[없는 페이지]]\n' >> "$A/2.LLM_WIKI/3.SOURCES/e2e 시험.md"
  git -C "$A" add -A
  git -C "$A" commit -qm "e2e: 깨진 링크" 2>/dev/null && fail "$name 깨진 링크가 커밋됨"
  git -C "$A" reset -q --hard HEAD
  ok "$name lint가 깨진 링크를 막음"

  # 5. Obsidian처럼 PATH가 짧은 곳에서 커밋 (Obsidian Git이 하는 커밋)
  printf -- '---\ntype: note\n---\n\n# 짧은 PATH 메모\n' > "$A/0.RAW/짧은 PATH.md" 2>/dev/null || { mkdir -p "$A/raw"; printf -- '# 짧은 PATH 메모\n' > "$A/0.RAW/짧은 PATH.md"; }
  git -C "$A" add -A
  # 짧은 PATH에는 git이 있는 폴더만 남긴다(맥은 /usr/bin, Windows Git Bash는 /mingw64/bin). ~/.local/bin은 없다.
  # Windows 프로그램은 SYSTEMROOT가 없으면 뜨지 않아 그것만 넘긴다.
  SHORT="$(dirname "$(command -v git)"):/usr/bin:/bin"
  env -i HOME="$HOME" PATH="$SHORT" ${SYSTEMROOT:+SYSTEMROOT="$SYSTEMROOT"} git -C "$A" -c user.name=obs -c user.email=o@example.invalid commit -qm "obsidian: 메모" \
    || fail "$name 짧은 PATH에서 커밋 실패 (훅이 yw-wiki를 못 찾음)"
  ok "$name 짧은 PATH(Obsidian) 커밋"
  # 앞선 커밋은 yw-wiki version이 push한다 (원격 main과 같게)
  "$BIN" version "$A" --force | grep -q "push" || fail "$name 앞선 커밋을 push하지 않음"
  [ -z "$(git -C "$A" rev-list origin/main..HEAD)" ] || fail "$name push 뒤에도 원격보다 앞섬"
  ok "$name 앞선 커밋 자동 push"

  # 6. 다른 기기(B): 원격이 앞서 있으면 yw-wiki version이 받는다
  "$BIN" version "$B" --force > "$TMP/v" || true
  grep -q "origin/main에서 .*개 받음" "$TMP/v" || { cat "$TMP/v"; fail "$name 다른 기기에서 원격 앞선 것을 받지 않음"; }
  [ -f "$B/2.LLM_WIKI/3.SOURCES/e2e 시험.md" ] || fail "$name 받은 뒤 파일 없음"
  ok "$name 다른 기기 자동 받기 — $(cat "$TMP/v")"

  # 6-1. gate: 이 PC가 push해 원격이 앞선 것은 통과, 다른 기기가 push한 것은 NEXT=sync
  "$BIN" sync "$A" >/dev/null || fail "$name gate 시험 전 sync 실패"
  printf -- '# 내 push\n' > "$A/0.RAW/내 push.md"
  git -C "$A" add -A && git -C "$A" commit -qm "e2e: 내 push" && git -C "$A" push -q origin main
  printf '{"at":0,"origin":""}' > "$A/.yw-wiki/last-fresh.json"   # 10분 재사용을 끄고 원격을 다시 읽게 한다
  "$BIN" gate "$A" > "$TMP/g" || { cat "$TMP/g"; fail "$name 내가 push한 뒤 gate가 멈춤"; }
  grep -q "^통과$" "$TMP/g" || { cat "$TMP/g"; fail "$name 내가 push한 뒤 gate 통과 아님"; }
  git -C "$B" pull -q --rebase origin main
  printf -- '# 다른 기기 push\n' > "$B/0.RAW/다른 기기 push.md"
  git -C "$B" add -A && git -C "$B" commit -qm "e2e: 다른 기기 push" && git -C "$B" push -q origin main
  printf '{"at":0,"origin":""}' > "$A/.yw-wiki/last-fresh.json"
  rc=0; "$BIN" gate "$A" > "$TMP/g" || rc=$?
  [ $rc = 6 ] && grep -q "^NEXT=sync$" "$TMP/g" || { cat "$TMP/g"; fail "$name 다른 기기가 push한 뒤 gate가 NEXT=sync로 멈추지 않음"; }
  "$BIN" sync "$A" >/dev/null || fail "$name 다른 기기 push 뒤 sync 실패"
  ok "$name gate: 내 push는 통과 · 다른 기기 push는 sync"

  # 7. main이 아니면 경고
  git -C "$B" checkout -q -b 다른-브랜치
  "$BIN" version "$B" --force | grep -q "main 기준이 아니다" || fail "$name main 아님 경고 없음"
  ok "$name main 아닌 브랜치 경고"
done

# 8. 길잡이: 목록 · 경로 · 확인 · doctor (임시 HOME의 등록)
sh "$WS" list | grep -q "^personal.*: " || fail "길잡이 목록"
[ -d "$(sh "$WS" path personal)" ] || fail "길잡이 경로"
sh "$WS" check > "$TMP/c" 2>&1 || true
grep -q "세팅 v$(cat "$SETTING/VERSION")" "$TMP/c" || { cat "$TMP/c"; fail "길잡이 check"; }
ok "길잡이 목록 · 경로 · check — $(cut -c1-140 "$TMP/c")"
echo "e2e 통과"
