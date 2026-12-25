set -eu
case "$1" in yay|paru) ;; *) exit 2 ;; esac
if command -v yay >/dev/null || command -v paru >/dev/null; then
    echo "Помощник AUR уже установлен."
    exit 0
fi
if pacman -Si "$1" >/dev/null 2>&1; then
    exec pkexec pacman --noconfirm -S --needed "$1"
fi
echo "Пакета $1 нет в локальном индексе pacman. Для сборки из AUR нужны git и base-devel."
tool=go
if [[ $1 == paru ]]; then tool=rust; fi
pkexec pacman --noconfirm -S --needed git base-devel "$tool"
dir=$(mktemp -d)
git clone --depth 1 "https://aur.archlinux.org/$1.git" "$dir/$1"
cd "$dir/$1"
printf 'Проверьте файлы в %s\n' "$PWD"
git ls-files
cat -v PKGBUILD
makepkg --noconfirm
mapfile -t packages < <(makepkg --packagelist)
pkexec pacman -U --needed --noconfirm "${packages[@]}"
