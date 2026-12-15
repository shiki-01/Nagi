#!/usr/bin/env bash
# latest.json に data_assets（辞書の差し替え配布。docs/android-release.md §3）を組み込む。
#
# 使い方: add-data-assets.sh <latest.json> <signed.json> <name> <version> <url> <min_app> <dest>
#   latest.json  本体 APK の署名済みマニフェスト（cargo xtask sign-update の出力）。ここへ書き戻す
#   signed.json  データ資産のファイルを cargo xtask sign-update で署名した出力（sha256 / signature を使う）
#   name/version/url/min_app/dest  data_assets の要素（max_app は常に null）
# 既に data_assets があれば同じ name の要素を置き換え、他は残す。jq が必要。
set -euo pipefail

if [ "$#" -ne 7 ]; then
  echo "usage: $0 <latest.json> <signed.json> <name> <version> <url> <min_app> <dest>" >&2
  exit 2
fi
latest="$1"; signed="$2"; name="$3"; version="$4"; url="$5"; min_app="$6"; dest="$7"

sha256="$(jq -er '.sha256' "${signed}")"
signature="$(jq -er '.signature' "${signed}")"

tmp="$(mktemp)"
trap 'rm -f "${tmp}"' EXIT
jq --arg name "${name}" --arg version "${version}" --arg url "${url}" \
   --arg sha256 "${sha256}" --arg signature "${signature}" \
   --arg min_app "${min_app}" --arg dest "${dest}" '
  .data_assets = (
    ((.data_assets // []) | map(select(.name != $name))) + [{
      name: $name, version: $version, url: $url,
      sha256: $sha256, signature: $signature,
      min_app: $min_app, max_app: null, dest: $dest
    }]
  )' "${latest}" > "${tmp}"
mv "${tmp}" "${latest}"
trap - EXIT
