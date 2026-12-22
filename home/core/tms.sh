config_file=$(mktemp "${XDG_RUNTIME_DIR:-/tmp}/tms.XXXXXXXX.toml")
trap 'rm -f "$config_file"' EXIT

theme_json="$TMS_THEME"
hl="$BASE06"; hl_txt="$BASE00"; bdr="$BASE03"; info="$BASE04"; prmpt="$BASE05"
if [ -r "$theme_json" ]; then
  hl="$(jq -r '.accent // empty' "$theme_json" 2>/dev/null || true)"; hl="${hl:-$BASE06}"
  hl_txt="$(jq -r '.base00 // empty' "$theme_json" 2>/dev/null || true)"; hl_txt="${hl_txt:-$BASE00}"
  bdr="$(jq -r '.base03 // empty' "$theme_json" 2>/dev/null || true)"; bdr="${bdr:-$BASE03}"
  info="$(jq -r '.base04 // empty' "$theme_json" 2>/dev/null || true)"; info="${info:-$BASE04}"
  prmpt="$(jq -r '.secondary // empty' "$theme_json" 2>/dev/null || true)"; prmpt="${prmpt:-$BASE05}"
fi

{
  echo 'search_dirs = []'
  echo 'bookmarks = ['
  project-index | jq -r '.[] | ((.name + "\t" + .path) | @json) + ","'
  echo ']'
  cat <<TOML
[picker_colors]
highlight_color = "$hl"
highlight_text_color = "$hl_txt"
border_color = "$bdr"
info_color = "$info"
prompt_color = "$prmpt"

TOML
} > "$config_file"
TMS_CONFIG_FILE="$config_file" $TMS_BIN "$@"
