---
name: yw-wiki-lint
description: "[{{wiki_name}}] 내부 단계: 위키 점검·자동 정리(lint · fix). 사람이 부르는 작업이 아니라 update·ingest·sync의 마지막 단계에서 돈다. yw-wiki fix로 누락·고아 페이지·목차·머리말·깨진 링크를 고치고 yw-wiki check로 오류 0을 확인하며, 판단이 필요한 것(충돌·같은 이름)만 질문으로 남긴다. 사람이 \"점검해줘\"라고 직접 말하면 그때도 쓴다."
---

# yw-wiki-lint — 점검 ({{wiki_name}})

`yw-wiki check`로 보고, 기계적인 것은 묻지 않고 고치며, 판단할 것은 `1.WIKI_CHANGES/questions/`에 남긴다. `maturity` · `owner_checked`는 lint가 올리거나 내리지 않는다.

## 흐름 (하네스)

단계는 `yw-wiki flow`가 하나씩 안내하고, 검사를 통과해야 다음으로 넘긴다. 단계를 건너뛰거나 순서를 바꾸지 않는다.

```sh
yw-wiki flow start lint
yw-wiki flow done --note "<이 단계에서 한 일 · 사용자 답>"   # 검사 실패면 고치고 다시
yw-wiki flow next                                        # 지금 단계 다시 보기
```

각 단계의 할 일과 검사는 `tools/flows/lint.toml`에 있다. optional 단계만 `skip --note "이유"`로 넘길 수 있다.

