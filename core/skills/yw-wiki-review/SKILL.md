---
name: yw-wiki-review
description: "[{{wiki_name}}] 내부 단계: 남은 질문(충돌·같은 이름·사실 확인·guide 확인)에 사람이 답하면 그 답을 기록하고 위키에 반영한다(review). 사람이 부르는 작업이 아니라 update·ingest·lint 끝에 질문이 남았을 때 이어서 돈다. 사람이 번호로 답했거나(\"1 ①, 2 맞다\") \"남은 질문 보여줘\"라고 하면 쓴다."
---

# yw-wiki-review — 질문과 반영 ({{wiki_name}})

결과는 사람이 정한 것만 반영된 위키다. 이 위키는 초안 승인 단계가 없어서, 여기서 다루는 것은 `1.WIKI_CHANGES/questions/`의 질문뿐이다. 무엇을 · 언제 · 몇 개씩 묻는지와 보고 문체는 [사람에게 보내는 출력](references/reading.md), 반영 절차·질문 파일·명령은 [실행 형식](references/workflow.md). 단계는 `yw-wiki flow start review`가 안내한다.

## 1. 확인

1. `yw-wiki sync`. 멈추면 그 안내대로 정리한다(reset·stash 금지).
2. `yw-wiki review status`로 답 대기·보류 질문을 오래된 순으로 본다. 질문마다 대상 페이지와 근거 원본을 다시 열어, 질문을 만든 뒤 원본이나 위키가 바뀌었으면 질문을 최신으로 고친다(이미 풀렸으면 log에 남기고 질문을 지운다).

## 2. 묻기

[묻기](references/reading.md#묻기)대로 3개씩, 질문마다 추천과 이유를 붙여 묻는다. 사람이 다른 일을 요청하면 그 일을 먼저 하고 남은 질문으로 돌아온다.

## 3. 기록과 반영

1. 사람이 답한 번호만 `yw-wiki review decide <id> --decision decided|deferred|dropped --quote "<사람 말 원문>"`으로 기록한다. 원문 인용 규칙은 [사람 판단 기록](references/workflow.md#사람-판단-기록).
2. 정한 것은 `yw-wiki review apply <id>`로 반영한다: 충돌은 고른 쪽으로 쓰고 다른 쪽은 Timeline·superseded로 남긴다, 같은 이름은 합치거나 이름을 나눈다, 사실 확인은 답한 사실을 근거(대화 원문)와 함께 쓴다, guide 확인은 `owner_checked` · `log confirm`.
3. `yw-wiki fix` → `yw-wiki index` → `yw-wiki log review "<요약>" "정함 N" "보류 M" "버림 K"` → `yw-wiki check` 오류 0 → 커밋·push.
4. [반영 보고](references/reading.md#업데이트검토-보고-템플릿)로 끝내고, 남은 질문이 있으면 이어서 3개를 묻는다.
