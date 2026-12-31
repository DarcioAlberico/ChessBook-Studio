# Installs the package, checks it, opens a book in it and takes it out again:
#     xvfb-run sh try_linux.sh DIST
# It changes the machine it runs on, and is meant for one that is thrown away.
set -eux
dist=$1
here=$(dirname "$0")
home=/usr/lib/chessbook-studio

sudo apt-get install -y "./$(ls "$dist"/*.deb)"
python "$here/package.py" --check $home
test "$(xdg-mime query default application/vnd.chess-pgn)" = chessbook-studio.desktop
desktop-file-validate /usr/share/applications/chessbook-studio.desktop

openbox &
sleep 1
python "$here/try_book.py" "$dist/livro.epub"
chessbook-studio "$dist/livro.epub" &
program=$!
sleep 20
import -window root "$dist/linux.png"
wmctrl -c 'ChessBook Studio'
sleep 5
if kill -0 $program; then
    echo 'It is still running'
    exit 1
fi
grep -r livro.epub "$HOME/.local/share" | head -3

# The one that is not installed too.
mkdir "$dist/solto"
tar -C "$dist/solto" -xJf "$(ls "$dist"/*.tar.xz)"
python "$here/package.py" --check "$dist/solto/chessbook-studio"

sudo apt-get remove -y chessbook-studio
test ! -e $home
