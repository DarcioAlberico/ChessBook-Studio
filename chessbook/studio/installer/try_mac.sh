# Installs the program from its disk image, checks it and has the system open a
# book in it and quit it:
#     sh try_mac.sh DIST
# It changes the machine it runs on, and is meant for one that is thrown away.
set -eux
dist=$1
here=$(dirname "$0")
name='ChessBook Studio'
app="/Applications/$name.app"

hdiutil attach -nobrowse -mountpoint /tmp/studio "$(ls "$dist"/*.dmg)"
test -L /tmp/studio/Applications
ditto "/tmp/studio/$name.app" "$app"
hdiutil detach /tmp/studio
codesign --verify --strict --verbose "$app"
python "$here/package.py" --check "$app"

python "$here/try_book.py" "$dist/livro.epub"
open -a "$app" "$dist/livro.epub"
sleep 20
screencapture -x "$dist/mac.png" || true
pgrep -f "$app/Contents/MacOS"
# What the Dock does, which the program answers by closing its window.
osascript -e "quit app \"$name\"" || true
sleep 5
if pgrep -f "$app/Contents/MacOS"; then
    echo 'It is still running'
    exit 1
fi
grep -r livro.epub "$HOME/Library/Application Support/ChessBook-Studio" | head -3
# Running it changed nothing of what is signed.
codesign --verify --strict --verbose "$app"
