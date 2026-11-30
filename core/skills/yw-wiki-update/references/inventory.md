# 조사 범위 기록

변경 기록 폴더(1.WIKI_CHANGES)의 <batch>/inventory.json에 조사 경계를 남긴다. 실제 반영 기록은 위키의 Git 이력과 `2.LLM_WIKI/log.md`·applied.jsonl이다.

- version: 1
- period: from/through, 시간대 포함 ISO 시각
- basis: last_apply/last_full_review. 각각 객체가 아니라 근거 경로·시각·범위를 담은 문자열 하나. 최초는 `"unknown: <전체 조사 이유>"`
- sources: wiki.toml의 활성 원천별 id(설정 별칭)·kind·location·status·reason·items
- 원천 status: scanned / partial / unavailable / not_applicable. 접근 실패는 unavailable. 빈 scanned는 실제 확인한 0건
- items: id·reference·status(reviewed/unread)·reason. reviewed이면 classification과 comparison(기존 페이지와 대조 결과) 필수. classification은 합치기 판정을 따른다: new(새 페이지)·update(보강·범위 다름·내가 바꿈)·same(같음, Evidence 한 줄)·duplicate(중복, 자동 병합)·conflict(충돌, 질문)·ask(사실 확인)·out_of_scope(넣지 않는 것, reason에 사유)

예: wiki.toml에 코드 저장소(`[sources.recorder]`, kind code)와 AI 세션(`[sources.claude-sessions]`, kind claude)을 등록한 경우.

```json
{
  "version": 1,
  "period": {"from": "2026-09-01T00:00:00+09:00", "through": "2026-09-30T23:59:59+09:00"},
  "basis": {
    "last_apply": "2026-08-recorder/applied.jsonl 2026-08-28T17:10:00+09:00, 2.GUIDES/개인 회의록 녹음기 방식 반영",
    "last_full_review": "2026-08-recorder/inventory.json, 2026-08-01~2026-08-31 전체 원천"
  },
  "sources": [
    {
      "id": "recorder", "kind": "code", "location": "~/code/recorder", "status": "scanned",
      "reason": "기간 안의 내 커밋(작성자 [me] names)을 모두 읽고 기존 페이지와 대조",
      "items": [
        {"id": "a1b2c3d", "reference": "recorder@a1b2c3d:src/save.ts:12-30", "status": "reviewed", "reason": "녹음 저장 주기를 5분으로 바꾼 내 커밋",
         "classification": "update", "comparison": "2.GUIDES/개인 회의록 녹음기 방식의 저장 주기 줄을 5분으로 보강"},
        {"id": "e4f5a6b", "reference": "recorder@e4f5a6b:README.md:3-8", "status": "reviewed", "reason": "기존 규칙을 다시 적은 문서",
         "classification": "same", "comparison": "2.GUIDES/개인 회의록 녹음기 방식과 같은 내용, Evidence 한 줄"}
      ]
    },
    {
      "id": "claude-sessions", "kind": "claude", "location": "~/.claude/projects/-path-to-project", "status": "scanned",
      "reason": "기간 안의 내 세션을 모두 읽음. 새 결정 없음", "items": []
    }
  ]
}
```

첫 실행이면 basis를 `"last_apply": "unknown: 반영 기록 없음"`, `"last_full_review": "unknown: 첫 실행이라 위키 생성 전 원천 전체 조사"`처럼 쓴다.

이번에 고르지 않은 원천(`scan/select.json`)은 not_applicable과 이유를 기록한다. 같은 kind의 서로 다른 폴더도 원천별로 기록한다.

`yw-wiki inventory 1.WIKI_CHANGES/<batch>/inventory.json --require-complete`

종료 0은 기록상 완료, 2는 유효하지만 미완료, 1은 형식 오류다. `--require-complete`는 파이프라인도 검사한다: 원천(scanned·partial)마다 `scan list`가 남긴 `scan/<id>.seen.json`, 그 `read` 항목이 모두 reviewed인지, `scan precheck`를 거친 `scan/<id>.json`, 묶음의 `usage.jsonl`. 하나라도 없으면 미완료(2)다. 결과의 `to_ask`는 conflict·ask로 분류한 항목이고, `to_apply`는 new·update·same·duplicate다(묻는 법은 yw-wiki-review reading.md "묻기"). 모든 활성 원천과 검토 항목이 완료되어야 through가 반환된다. 선언된 기록의 일관성을 검사할 뿐 실제 원천 누락·읽기·의미 대조를 보증하지 않는다. 다음 실행은 전체 조사 경계와 미반영·보류 항목을 함께 이어받는다.
