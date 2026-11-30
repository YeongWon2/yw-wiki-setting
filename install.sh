#!/bin/sh
# 이 PC에 yw-wiki CLI를 ~/.local/bin에 두고, 길잡이 스킬 · 볼트 목록(~/.config/wiki/vaults.toml)을 깐다.
#   sh install.sh        (세팅 폴더 어디서든)
# 실행 파일은 이 세팅 버전(VERSION)의 GitHub 릴리스에서 받아 SHA-256을 확인하고, 받지 못하면 cargo로 직접 빌드한다.
# 시험용: YW_RELEASE_BASE=file:///경로 로 받는 곳을 바꾼다. YW_FORCE_BUILD=1 이면 바로 빌드한다.
set -eu
S=$(cd "$(dirname "$0")" && pwd)
BIN="$HOME/.local/bin"
mkdir -p "$BIN"

asset() {
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) echo yw-wiki-darwin-arm64 ;;
    Darwin-x86_64) echo yw-wiki-darwin-x86_64 ;;
    Linux-x86_64) echo yw-wiki-linux-x86_64 ;;
    *) return 1 ;;
  esac
}

sha() { if command -v shasum >/dev/null 2>&1; then shasum -a 256 "$1"; else sha256sum "$1"; fi | cut -d' ' -f1; }

download() {
  [ -n "${YW_FORCE_BUILD:-}" ] && return 1
  A=$(asset) || { echo "이 OS · CPU용 릴리스 파일이 없다"; return 1; }
  V=$(cat "$S/VERSION")
  if [ -n "${YW_RELEASE_BASE:-}" ]; then
    BASE=${YW_RELEASE_BASE%/}
  else
    REPO=$(git -C "$S" remote get-url origin 2>/dev/null | sed -e 's#^https://github.com/##' -e 's#^git@github.com:##' -e 's#\.git$##')
    case "$REPO" in */*) ;; *) echo "세팅 origin이 github가 아니다"; return 1 ;; esac
    BASE="https://github.com/$REPO/releases/download/v$V"
  fi
  T=$(mktemp -d)
  trap 'rm -rf "$T"' EXIT
  curl -fsSL --max-time 120 -o "$T/SHA256SUMS" "$BASE/SHA256SUMS" || { echo "릴리스 v$V 받기 실패"; return 1; }
  curl -fsSL --max-time 120 -o "$T/$A" "$BASE/$A" || { echo "릴리스 v$V 받기 실패"; return 1; }
  WANT=$(awk -v n="$A" '$2==n || $2=="*"n {print tolower($1)}' "$T/SHA256SUMS")
  GOT=$(sha "$T/$A")
  [ -n "$WANT" ] && [ "$WANT" = "$GOT" ] || { echo "SHA-256이 맞지 않아 버린다"; return 1; }
  chmod 755 "$T/$A"
  mv -f "$T/$A" "$BIN/yw-wiki"
  echo "릴리스 v$V 실행 파일을 받았다"
}

if ! download; then
  command -v cargo >/dev/null 2>&1 || { echo "cargo가 없다 — brew install rust"; exit 1; }
  echo "직접 빌드한다"
  CARGO_TARGET_DIR="$HOME/.cache/yw-wiki/target" cargo install --quiet --locked --force --path "$S/cli" --root "$HOME/.local"
fi
"$BIN/yw-wiki" setting install --from "$S"
case ":$PATH:" in
  *":$BIN:"*) ;;
  *) echo "PATH에 ~/.local/bin이 없다 — ~/.zshrc에 export PATH=\"\$HOME/.local/bin:\$PATH\"를 더한다" ;;
esac
"$BIN/yw-wiki" --version
