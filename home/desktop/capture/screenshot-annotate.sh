region=$(slurp -d) || exit 0
grim -g "$region" - | satty --filename -
