set -eu
if ! command -v flatpak >/dev/null; then
    case "$1" in
        pacman) pkexec pacman --noconfirm -S --needed flatpak ;;
        apt-get) pkexec apt-get -y update && pkexec apt-get -y install flatpak || exit 1 ;;
        zypper) pkexec zypper --non-interactive install flatpak ;;
        dnf|yum) pkexec "$1" -y install flatpak ;;
        apk) pkexec apk add flatpak ;;
        xbps-install) pkexec xbps-install -y -S flatpak ;;
        *) exit 2 ;;
    esac
fi
for scope in --user --system; do
    names=$(flatpak remotes "$scope" --columns=name)
    if printf '%s\n' "$names" | grep -Fxq flathub; then exit 0; fi
done
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak remote-modify --user --enable flathub
flatpak update --user --appstream flathub
