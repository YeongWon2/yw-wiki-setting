---
name: yw-wiki-update
description: "[{{wiki_name}}] 위키 업데이트. 마지막 업데이트 이후 내가 한 작업(AI 세션·코드 저장소·원본 노트·노트형 도구)을 위키와 전체 대조해, 근거 있는 지식만 걸러 바로 반영하고 충돌만 질문으로 남긴다. 끝에 점검·정리(누락·고아 페이지)를 CLI가 자동으로 한다. \"{{wiki_name}} 업데이트해줘\", \"최근 작업 반영해줘\" 요청에 쓴다. 지정한 자료 하나를 넣는 것은 yw-wiki-ingest(갱신), 원격 최신만 받는 것은 yw-wiki-sync(동기화)."
---

# yw-wiki-update — 업데이트 ({{wiki_name}})

경로는 위키 루트 기준: 설정 wiki.toml, 원본 0.RAW, 변경 기록 1.WIKI_CHANGES, 위키 2.LLM_WIKI. 규칙은 AGENTS.md. 결과물은 조사 기록(inventory.json)·판단 보고서(overview.md)·위키 변경·남은 질문이다. 초안 승인 단계는 없다: 걸러 남은 지식은 바로 반영하고 충돌만 묻는다. 특정 자료만 지정한 요청은 [yw-wiki-ingest](../yw-wiki-ingest/SKILL.md), 위키에 대한 질문은 [yw-wiki-query](../yw-wiki-query/SKILL.md). 단계는 `yw-wiki flow start update`가 안내한다.

## 0. 순서 원칙

- 묻는 것은 한 번이다: 반영이 끝난 직후, 같은 응답에서 [묻기](../yw-wiki-review/references/reading.md#묻기)대로 묻고 [보고 템플릿](../yw-wiki-review/references/reading.md#업데이트검토-보고-템플릿)의 틀로 쓴다. 조사 전·조사 중에는 사람을 기다리지 않는다. 그 사이에 생긴 확인거리는 질문 목록에 합친다.
- 실패는 바로 알린다: 에이전트 띄우기 실패, 커넥터 끊김, CLI 명령 오류, 검사(precheck·inventory·check) 거부가 생기면 그 자리에서 한 줄로 알린다(무엇이 · 어디서 · 무엇이 빠지나 · 다음에 할 일). 기다리지 않고 나머지를 계속하고, 질문 첫 줄에 실패·미완료를 다시 적는다. 성공처럼 보고하지 않는다.
- 예외는 계속하면 안 되는 경우뿐이다: sync가 고친 파일 때문에 멈췄을 때(아래 1번), 수집할 원천을 고를 때(아래 2번).

## 1. 범위

요청에 링크·파일이 함께 오면 시작 전에 [링크를 받으면](references/sources.md#링크를-받으면)대로 가리고, 묻지 않고 그 자료부터 [yw-wiki-ingest](../yw-wiki-ingest/SKILL.md)로 반영한다.

1. `yw-wiki sync`. 종료 코드 3이면 멈춘 저장소를 안내대로 정리하고 다시 실행한다(reset·stash 금지). 커밋하지 않은 변경으로 멈췄으면 고친 파일을 보여 주고 저장할지 묻는다.
2. **넣을 작업 고르기(매번)**: 묶음 이름(`YYYY-MM-DD-<주제>`)을 정하고 `yw-wiki scan select <batch> [--since D]`를 실행한다. CLI가 이 PC에서 기간 안에 내 작업이 있는 곳(내 커밋이 있는 저장소 · Claude/Codex 세션 폴더 · 0.RAW)을 찾아 후보로 보인다. 원천은 미리 등록하지 않는다. 업데이트마다 선택 창(복수 선택)으로 "어떤 작업을 넣을까요?"를 묻고, 후보가 많으면 저장소 · 세션으로 나눠 보이며 나머지는 기타로 받는다. 고른 것은 `yw-wiki scan select <batch> --sources <id,…>`로 기록한다.
3. 기간: 사람이 기간을 정하면 그대로 쓴다. 정하지 않으면 `yw-wiki review status`·이전 inventory.json·applied.jsonl·`2.LLM_WIKI/log.md`로 마지막 전체 업데이트를 확인하고 그 이후를 조사한다. 기록이 없으면(처음) 최근 1개월만 조사하고, 끝난 뒤 "그 이전 기간도 가져올까요?"를 선택지로 묻는다: 1주 · 1개월 · 3개월 · 1년 · 모두(길수록 느리고 토큰이 많이 든다고 함께 적는다) · 그만. 쓴 기간과 근거를 overview.md에 적는다.
4. `yw-wiki registry`의 바뀜·옮겨짐·없어짐 인용과 그 영향 페이지를 조사 대상에 넣는다. 옮겨짐은 인용 경로만 고친다.
5. `yw-wiki review status`에 남은 답 대기·보류 질문을 이번 질문에 올린다.

## 2. 조사

[원천](references/sources.md)에 따라 내 작업을 모으고 위키와 대조한다. 원본을 먼저 읽고 대조하되, 원천마다 읽기 에이전트 하나를 두고 모두 함께 진행하며 바뀐 것·새 것만 연다([조사 나누기](references/sources.md#조사-나누기)). 단계마다 `yw-wiki scan usage`로 시간·토큰을 남긴다. 결과물(커밋·파일)이 1차 근거, 대화는 판단 이유의 근거다. 내 결정과 모델 제안, 계획과 결과, 지금 방식과 과거 기록을 구분한다.

1. `yw-wiki scan list <batch>` → 원천별 읽을 목록(`scan/<id>.seen.json`, 바뀐 것만).
2. `yw-wiki scan estimate <batch>` → 규모·예상 시간·토큰을 사람에게 알린다(기다리지 않는다).
3. 읽기 에이전트(`source-searcher` · `connector-searcher`)를 원천마다 하나씩 함께 띄운다. 결과는 `scan/<id>.json`.
4. 메인이 `yw-wiki scan precheck` → `record` → `merge`로 [조사 기록](references/inventory.md)을 만들고 `yw-wiki inventory <경로> --require-complete`로 검사한다. 읽지 못한 자료는 미확인으로 남긴다.
5. `yw-wiki scan candidates <batch>`의 카드로 메인이 합치기 판정을 고른다(메인이 최상위 모델이 아니면 `wiki-analyst`).

## 3. 반영과 질문

[yw-wiki-ingest](../yw-wiki-ingest/SKILL.md)의 거르기로 지식만 골라 반영한다: new·update·same은 바로 쓰고, duplicate는 합치고, conflict·같은 이름·ask는 `1.WIKI_CHANGES/questions/`에 질문으로 남긴다([실행 형식](../yw-wiki-review/references/workflow.md)). 반영 뒤 `yw-wiki fix`(누락·고아 페이지·목차·머리말·깨진 링크 자동 정리, [자동 정리](../yw-wiki-review/references/workflow.md#자동-정리)) → `yw-wiki log update "<묶음>" "source N" "새 페이지 M" "같음 N" "보강 N" "범위 N" "합침 N" "모순 N"` → `yw-wiki check` 오류 0 → 커밋·push.

`1.WIKI_CHANGES/<batch>/overview.md`에 조사 범위·미확인 → 반영한 것 → 넣지 않은 것과 사유 → 확정 대기 → 질문을 적는다. 첫 줄은 반영 건수와 질문 수.

반영이 끝나면 사람이 묻기 전에 같은 응답에서 [보고 템플릿](../yw-wiki-review/references/reading.md#업데이트검토-보고-템플릿)으로 보고하고 [묻기](../yw-wiki-review/references/reading.md#묻기)대로 질문을 보내며, 물을 것이 없을 때까지 이어 간다(`ASK_NOW=` 줄이 그 신호다). 답을 받으면 `yw-wiki review decide` → `apply`로 반영한다. 조사 완료(inventory)와 실제 반영(applied.jsonl·main 커밋)은 따로 기록한다.
