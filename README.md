# yw-wiki-setting

**개인 LLM 위키를 만들고 같은 규칙으로 맞추는 세팅이다. 위키 내용은 없다.**

![version](https://img.shields.io/github/v/tag/YeongWon2/yw-wiki-setting?label=version&sort=semver)
![rust](https://img.shields.io/badge/cli-rust-000000?logo=rust&logoColor=white)
![license](https://img.shields.io/badge/license-MIT-blue)

> 원격 저장소(`YeongWon2/yw-wiki-setting`)를 지우지 않는다. 위키들이 여기 릴리스 태그를 받아 맞춘다.

## 3초 요약

1. 위키를 만들 때 이 세팅으로 폴더 구조 · 템플릿 · 규칙(`AGENTS.md`)을 깐다.
2. 위키 안에서 사람은 네 마디만 한다: 동기화해줘 · 업데이트해줘 · 갱신해줘(넣어줘) · 찾아줘. 점검 · 정리 · 고아 연결 · 목차 · 기록 · push는 CLI 파이프라인이 한다.
3. 세팅이 바뀌면 `yw-wiki setting check`가 모든 위키를 최신 릴리스로 맞춘다.

## 새 PC에서 시작하기

```sh
git clone https://github.com/YeongWon2/yw-wiki-setting ~/.local/share/wiki/yw-wiki-setting
sh ~/.local/share/wiki/yw-wiki-setting/install.sh   # 릴리스 실행 파일을 받아(SHA-256 확인) ~/.local/bin에, 길잡이 스킬 · 볼트 목록을 깐다
yw-wiki setting register <위키 폴더>     # 받아 둔 위키마다
```

새 위키는 `yw-wiki setting new-vault --profile personal --path <폴더>`. 그다음부터 `yw-wiki setting check`(길잡이 · 세션 시작 · 모든 스킬이 먼저 돌림)가 세팅 · 실행 파일 · 전역 스킬 · 위키를 main의 최신 릴리스로 맞춘다. 실행 파일이 세팅보다 낡았으면 그 버전의 릴리스 실행 파일을 받아 SHA-256을 확인하고, 받지 못하면 세팅 사본의 `cli/`로 빌드한다(그때만 `brew install rust` 필요). `wiki-setting`은 `yw-wiki setting`의 예전 이름으로 그대로 쓸 수 있다.

## v3에서 올리기 (v4, 메이저)

폴더가 번호 폴더로 바뀌었다: `raw/` → `0.RAW/{0.DAILY,1.NOTES,2.ASSETS}`, `review/` → `1.WIKI_CHANGES/questions/`, `wiki/` → `2.LLM_WIKI/{0.CONCEPTS,1.ENTITIES,2.GUIDES,3.SOURCES,4.SYNTHESIS,5.DECISIONS,6.CAREER}`. 사람이 하는 말은 넷(동기화 · 업데이트 · 갱신 · 찾기)으로 줄고, 검토 · 점검은 그 작업 안의 단계가 됐다. 위키마다 한 번:

1. `yw-wiki setting upgrade --yes`(등록한 모든 위키, 하나만은 `yw-wiki setting upgrade <볼트 id> --yes`) — 폴더를 옮기고 위키 · 질문 · Obsidian 설정 속 경로를 고친다(원본 파일 내용은 바꾸지 않는다)
2. 위키에서 `yw-wiki fix` → `yw-wiki check` 오류 0을 보고 커밋 · push

## Python판에서 올리기 (v3, 메이저)

도구가 Python 스크립트에서 Rust CLI(`yw-wiki`)로 바뀌었다. PC마다 한 번:

1. Rust 설치(https://rustup.rs, 맥은 `brew install rust`) → `sh ~/.local/share/wiki/yw-wiki-setting/install.sh` (세팅 사본이 새 태그에 있어야 한다)
2. `yw-wiki setting upgrade --yes` — 위키의 `tools/*.py`를 지우고 흐름 · 훅 · 스킬을 `yw-wiki` 명령으로 바꾼다
3. 위키에서 `yw-wiki check` 오류 0을 보고 커밋 · push

옛 길잡이(`bin/wiki-setting`)가 python으로 불려도 `yw-wiki setting`으로 넘어가므로, 1번 전에는 "yw-wiki가 없다"고만 알린다.

## 쓰기

| 하려는 것 | 명령 |
|---|---|
| 새 위키 만들기 | `yw-wiki new --profile personal --dest <경로>` |
| 위키에 새 버전 반영 | `yw-wiki upgrade <위키 경로> --setting .` (메이저는 `--yes`) |
| 세팅 바꾼 뒤 점검 | `sh check.sh` (단위 시험) → `sh e2e.sh <개인 위키>` (실제 위키 복사본으로 사용 시나리오) → `yw-wiki audit-links <위키들> . --online` (링크 · 낡은 표현). 모두 통과한 커밋에만 `vX.Y.Z` 태그 |
| 이 PC에 CLI · 길잡이 깔기 | `sh install.sh` → `yw-wiki setting register <위키 폴더>` (볼트 목록 `~/.config/wiki/vaults.toml`) |
| CLI 고치기 | `cli/src/`(Rust). 명령 목록은 `yw-wiki --help`, 각 명령은 `yw-wiki <명령> --help` |

## 위키 안에서 말하기 (스킬 6개, 사람이 부르는 것 4개)

| 말 | 스킬 | 하는 일 |
|---|---|---|
| 동기화해줘 | `yw-wiki-sync` | main으로 맞추기 · 세팅 반영 · 합쳐진 브랜치 지우기 · 반영 안 된 원본 · 남은 질문 알리기 |
| 업데이트해줘 | `yw-wiki-update` | 요청한 작업만(방금 한 작업, 또는 이름을 댄 작업) 원천별로 읽어 대조하고 근거 있는 것만 바로 반영. 다른 작업은 말할 때만 |
| 갱신해줘 · 넣어줘 | `yw-wiki-ingest` | 지정한 자료 하나를 걸러 바로 반영 |
| 찾아줘 | `yw-wiki-query` | 목차부터 읽고 근거 링크로 답함 |
| (내부) | `yw-wiki-review` · `yw-wiki-lint` | 질문 반영 · 점검. 위 작업 끝에 돈다 |

중복은 자동으로 합치고, 충돌 · 같은 이름 후보 · 사실 확인 · guide 확인만 `1.WIKI_CHANGES/questions/`에 질문으로 남겨 작업 끝에 3개씩 묻는다.

## 더 보기

- 왜 이렇게 만들었나: [docs/철학.md](docs/철학.md)
- 공통 규칙: `core/AGENTS.core.md` · 개인: `profiles/personal/AGENTS.profile.md`
- 위키에 까는 사람용 안내 · 하네스 구조: [core/docs/설명서.md](core/docs/설명서.md) · [core/docs/아키텍처.md](core/docs/아키텍처.md)
- 템플릿: core 6개(entity · concept · source · synthesis · decision · review), 개인 4개(achievement · daily · guide(원칙 · 규칙 · 절차, `2.LLM_WIKI/2.GUIDES/`) · concept에 My understanding 칸을 더한 판), 개인 시드 페이지(`profiles/personal/seed/`: 새 위키에 `내 방식 지도`를 한 번 깐다. 이미 있으면 그대로)
- 버전: `VERSION`

## 기여

버그 · 제안 · 질문은 [이슈](https://github.com/YeongWon2/yw-wiki-setting/issues/new/choose)로 남긴다. 코드는 PR로만 받고, 관리자가 승인해야 main에 들어간다. 라벨과 순서는 [CONTRIBUTING.md](CONTRIBUTING.md)에 있다.

## 라이선스

[MIT](LICENSE)
