region=$(slurp) || exit 0
if ! text=$(grim -g "$region" - | tesseract stdin stdout -l eng+rus 2>/dev/null); then
  notify-send -a "OCR" "Could not read the selected region"
  exit 1
fi
if [ -z "${text//[[:space:]]/}" ]; then
  notify-send -a "OCR" "No text found"
  exit 0
fi
printf '%s' "$text" | wl-copy
notify-send -a "OCR" "Text copied to clipboard"
