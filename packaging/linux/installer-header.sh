#!/usr/bin/env bash
# Ekkya Studio — user installer, no administrator rights needed.
set -euo pipefail
mode=auto
desktop=()
prefix=()
while (($#)); do
    case "$1" in
        --help|-h)
            printf '%s\n' "Ekkya Studio @VERSION@ · Linux x86_64" \
                "  --install       Install for this user without a GUI" \
                "  --prefix PATH   Choose an installation folder" \
                "  --info          Show version, folder and free space without installing" \
                "  --no-desktop    Do not add a desktop shortcut" \
                "  --check         Verify the file and start-up dependencies only" \
                "  --gui           Require the graphical installer"
            exit 0 ;;
        --install) mode=install ;;
        --info) mode=info ;;
        --prefix) prefix=(--prefix "${2:?--prefix requires a directory}"); shift ;;
        --no-desktop) desktop=(--no-desktop) ;;
        --check) mode=check ;;
        --gui) mode=gui ;;
        *) echo "Unknown option $1" >&2; exit 2 ;;
    esac
    shift
done
error() {
    printf '%s\n' "$1" >&2
    if [[ $mode == gui || $mode == auto ]] && command -v kdialog >/dev/null 2>&1; then
        kdialog --title 'Ekkya Studio' --error "$1" || true
    fi
    exit 1
}
[[ $(uname -sm) == "Linux x86_64" ]] || error 'Ekkya Studio requires Linux x86_64.'
for tool in tar gzip tail sha256sum realpath mktemp stat du sort; do
    command -v "$tool" >/dev/null || error "Missing $tool"
done
work=$(mktemp -d -- "${TMPDIR:-/tmp}/ekkya-setup-XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
trap 'exit 130' HUP INT TERM
archive="$work/ekkya.tar.gz"
mkdir "$work/files"
tail -c +@OFFSET@ -- "$0" > "$archive"
printf '%s  %s\n' "@SHA256@" "$archive" | sha256sum --check --status - || error "The installation file is damaged. Файл установки повреждён."
tar --no-same-owner -xzf "$archive" -C "$work/files" || error "Cannot unpack Ekkya Studio."
rm -f -- "$archive"
# Check the supplied ELFs before changing an existing installation.
diagnostic=$(bash "$work/files/launch.sh" --help 2>&1) || error "Не удалось запустить Ekkya Studio. $diagnostic"
[[ $diagnostic == 'Ekkya Studio'* ]] || error 'Unexpected application version.'
if [[ $mode == check ]]; then
    echo 'Ekkya Studio @VERSION@ · package integrity and operator startup OK'
    exit 0
fi
export EKKYA_TEMP_BUNDLE
EKKYA_TEMP_BUNDLE=$(cd "$work/files" && pwd -P)
setup="$work/files/install.sh"
if [[ $mode == info ]]; then
    bash "$setup" --info "${prefix[@]}"
    exit 0
fi
if [[ $mode != install ]]; then
    result=77
    if command -v python3 >/dev/null; then
        result=0
        python3 "$work/files/wizard.py" "${desktop[@]}" "${prefix[@]}" || result=$?
        if [[ $result != 77 ]]; then exit "$result"; fi
    fi
    if command -v kdialog >/dev/null && [[ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]]; then
        folder=$(bash "$setup" --default-root "${prefix[@]}")
        folder=$(kdialog --title 'Папка Ekkya Studio' --inputbox 'Куда установить программу?' "$folder") || exit 0
        info=$(bash "$setup" --info --prefix "$folder" 2>&1) || error "$info"
        kdialog --title 'Ekkya Studio' --yesno "$info" || exit 0
        bash "$setup" --prefix "$folder" "${desktop[@]}" || error "Не удалось завершить установку."
        kdialog --title 'Ekkya Studio' --msgbox 'Установка завершена. Откройте Ekkya Studio из меню приложений.'
        exit 0
    fi
    if [[ $mode == gui ]]; then error 'Install GTK 3 and PyGObject, or run with --install.'; fi
    if [[ -t 0 ]]; then
        folder=$(bash "$setup" --default-root "${prefix[@]}")
        read -r -p "Папка установки [$folder] " chosen
        prefix=(--prefix "${chosen:-$folder}")
        bash "$setup" --info "${prefix[@]}"
        read -r -p 'Продолжить? [y/N] ' answer
        [[ $answer == [yYдД]* ]] || exit 0
    else
        error 'No graphical session. To install without prompts, run with --install.'
    fi
fi
bash "$setup" "${desktop[@]}" "${prefix[@]}"
exit 0

