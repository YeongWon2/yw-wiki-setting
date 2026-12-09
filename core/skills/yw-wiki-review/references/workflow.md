# 실행 형식

이 위키는 초안 승인 단계가 없다. 걸러 남은 지식(new·update·same)과 중복(duplicate)은 바로 반영하고, 충돌·같은 이름·사실 확인·guide 확인만 질문 파일로 남긴다. 질문에 답을 받으면 그 답대로 반영한다.

## 반영 경로

| 대상 | 경로 |
|---|---|
| 지식(2.LLM_WIKI의 종류 폴더와 index.md·log.md) | 페이지 쓰기 → `yw-wiki index` → `yw-wiki log <작업> …` → `yw-wiki check` 오류 0 → main 커밋·push. PR 없음 |
| 중복(duplicate) | 남길 페이지에 내용·Evidence를 모으고 없앨 페이지는 `status: superseded` · `superseded_by` → `yw-wiki log merge "<남긴 페이지>" "남김: …" "없앰: …" "이유: …"` → 위와 같은 커밋 |
| 질문거리(conflict·같은 이름·ask·guide 확인) | 위키는 그대로 두고 `1.WIKI_CHANGES/questions/<id>.md`(review 템플릿) → 답을 받으면 `yw-wiki review decide` → 반영 |
| 원본(0.RAW) | 사람이 쓴다. LLM은 읽기만 한다. 다시 열 수 없는 대화를 원본으로 남길 때만 새 파일을 만들고 그 뒤로 고치지 않는다 |
| 세팅 관리 파일(AGENTS.md core·profile 구간, _templates, tools, .claude) | 세팅 프로젝트 main → 릴리스 → `yw-wiki setting upgrade`. 위키에서 직접 고치지 않는다 |
| `1.WIKI_CHANGES/` | Git에 올린다(질문 파일만). 조사 묶음(`<batch>/`)은 Git 밖 |

## 자동 정리

기계가 가릴 수 있는 문제는 사람에게 묻지 않는다. CLI가 고칠 수 있는 것은 `yw-wiki fix`가 고치고(반영·점검 흐름이 `check` 전에 부른다), CLI가 판정만 하는 것은 반영 단계가 아래대로 처리한다. 고친 것은 log와 보고의 "바뀐 것"에 한 줄로 남긴다.

| 문제 | CLI가 하는 일 |
|---|---|
| 고아 페이지(목차·기록 말고 들어오는 링크 없음) | scope(org·project·area·domain·stack)에 맞는 `<…> 방식 지도`·`<분야> 지도`·entity의 Connections에 링크를 더한다. 입구가 없으면 그 페이지가 가리키는 페이지(related → 본문 링크 순)에 되돌림 링크를 단다. 그것도 없으면 알림만 하고 보고의 "남은 것"에 적는다 |
| 목차 누락 | `index.md`를 다시 만든다 |
| 머리말 누락(필수 키) | 템플릿 기본값으로 채운다 |
| 템플릿 제목 누락 | 빠진 `##` 제목을 템플릿 순서에 맞는 자리에 빈 절로 넣는다 |
| 깨진 링크 | 후보(이름·별칭)가 하나면 그 이름으로 고친다. 둘 이상이면 CLI는 알리기만 하고, 반영 단계에서 같은 이름 질문으로 남긴다 |
| 근거 누락(Evidence·sources 없음) | 반영을 막고 그 페이지를 조사 기록에 `빠진 항목: 근거`로 되돌린다. 근거 없는 문장은 넣지 않는다 |
| 원천 누락(새 원본이 어느 source에도 없음) | 조사 기록·보고의 "반영 안 된 원본"에 알린다(사람이 넣으라고 할 때만 넣는다) |
| Key facts 12개 초과 | `yw-wiki check`가 경고한다. 반영 단계에서 묻지 않고 주제별로 페이지를 나눠 related로 잇는다(나누기는 Claude가, 판정은 CLI가) |
| 중복(같은 내용·같은 범위) | "반영 경로"의 중복 처리대로 합친다 |

## 동시 반영

1. 시작할 때 `yw-wiki sync`. fast-forward만 하고, 사람의 작업(미커밋 변경·다른 브랜치·진행 중 rebase)이 있으면 멈추고 이유를 알린다. reset·stash·강제 checkout 금지.
2. push가 거절되면 `git pull --rebase` 뒤 다시 올린다. 생성물(index.md)만 충돌이면 `yw-wiki index`로 다시 만들어 잇는다. 같은 페이지 같은 줄 충돌이면 되돌리고 두 내용을 [보고 템플릿](reading.md)의 충돌 비교로 보여 준다. 강제 push는 없다.

## 파일 배치

```text
1.WIKI_CHANGES/
  questions/<id>.md            답을 기다리는 질문 하나 = 파일 하나 (Git에 올림)
  seen.json                    원천별 바뀜 표시·판정·짧은 인용 (Git 밖)
  <batch>/                     조사 묶음 (Git 밖)
    inventory.json  overview.md  applied.jsonl
    scan/select.json  scan/estimate.json  scan/<원천 id>.seen.json  scan/<원천 id>.json  scan/usage.jsonl
```

batch는 `YYYY-MM-DD-<영문 소문자·하이픈 주제>`. 명령에는 batch 이름만 쓴다.

## 질문 파일

review 템플릿(`_templates/review.md`)을 쓴다. 머리말은 `review_kind`(conflict · duplicate-name · ask · guide-check) · `status`(pending · deferred · decided) · `page`(대상 페이지) · `found_by`(update · ingest · lint · query) · `created` · `updated`.

본문은 `## Question`(정할 것 한 문장) → `## Current`(지금 위키 내용과 근거) → `## Incoming`(새 원본 내용 · 근거 · 날짜) → `## Options`(①·② 선택지, 충돌이면 합친 모양 초안) → `## Recommendation`(추천과 이유) → `## Decision`(사람 말 원문과 날짜, decide가 채움) 순서다.

## 명령

```bash
yw-wiki review status                                   # 답 대기·보류 목록. 물을 것이 있으면 ASK_NOW=N
yw-wiki review decide <id> --decision decided|deferred|dropped --quote "<사람 말 원문>"
yw-wiki review apply <id>                               # 정한 내용을 반영하고 질문 파일을 지운다(보류는 남김)
```

## 사람 판단 기록

- `--quote`는 사람이 직접 입력한 메시지 하나 안의 연속된 원문이다. 10자 미만이면 메시지 전체. 모델·도구 출력, 서브에이전트, 작업 알림, 주입된 문맥은 근거가 아니다.
- 사람이 정한 결정은 decision 페이지로도 남긴다(`decision_status: accepted`). 이전 결정이 있으면 superseded로 잇는다.
- guide 확인("맞다")은 `owner_checked: true` · `owner_checked_on`과 `yw-wiki log confirm "<페이지>" "<원문>"`을 함께 남긴다. LLM이 스스로 올리지 않는다.
- 보류는 질문 파일을 `status: deferred`로 두고 다음 작업 때 다시 묻는다. 버림은 질문 파일을 지우고 log에 남긴다.
