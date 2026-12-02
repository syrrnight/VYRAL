latest_nightly_tag() {
  gh api --paginate "repos/$GITHUB_REPOSITORY/releases?per_page=100" \
    --jq '.[] | select(.prerelease and (.draft | not) and (.tag_name | test("^v[0-9]+\\.[0-9]+\\.[0-9]+-nightly\\.[0-9]+$"))) | .tag_name' |
    sort -V | tail -1
}

next_build_code() {
  # The signed 1.0.1 Android migration APK uses build 7 outside the release feed.
  local highest=7 tag code
  for tag in "$@"; do
    [[ -n "$tag" ]] || continue
    code="$(gh release download "$tag" --repo "$GITHUB_REPOSITORY" --pattern release-info.json --output - |
      jq -er --arg version "${tag#v}" 'select(.version == $version) | .buildCode | select(type == "number" and floor == . and . >= 1 and . <= 65535)')" || return 1
    if (( code > highest )); then highest=$code; fi
  done
  if (( highest >= 65535 )); then
    echo '::error::The next build code exceeds the desktop release limit.' >&2
    return 1
  fi
  echo "$((highest + 1))"
}
