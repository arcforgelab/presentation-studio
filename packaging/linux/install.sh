#!/usr/bin/env bash
# Per-user installation. Program releases and desktop integration never share the
# application's document directory. Prior releases remain available for recovery.
set -euo pipefail
presenter_bundle_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
presenter_install_root=${PRESENTER_INSTALL_ROOT:-}
presenter_bin_dir=${PRESENTER_BIN_DIR:-"$HOME/.local/bin"}
presenter_data_home=${PRESENTER_DATA_HOME:-"${XDG_DATA_HOME:-$HOME/.local/share}"}
presenter_desktop_dir=${PRESENTER_DESKTOP_DIR:-}
presenter_desktop=true
presenter_mode=install
while (($#)); do
    case "$1" in
        --prefix) presenter_install_root=${2:?--prefix requires a directory}; shift 2 ;;
        --default-root) presenter_mode=root; shift ;;
        --plan) presenter_mode=plan; shift ;;
        --info) presenter_mode=info; shift ;;
        --no-desktop) presenter_desktop=false; shift ;;
        --help|-h)
            printf '%s\n' 'Ekkya Studio — user installation' \
                'Usage: ./install.sh [--prefix PATH] [--no-desktop] [--info]' \
                'Installs a menu entry and, when configured, a desktop shortcut.' \
                'Requires no administrator privileges and keeps application data.'
            exit 0 ;;
        *) printf 'Unknown option: %s\n' "$1" >&2; exit 2 ;;
    esac
done
presenter_state_dir="$presenter_data_home/ru.ekkya.Studio"
presenter_location_file="$presenter_state_dir/install-location"
if [[ -z "$presenter_install_root" ]]; then
    presenter_install_root="$HOME/.local/opt/presentation-studio"
    if [[ -f "$presenter_location_file" && ! -L "$presenter_location_file" ]]; then
        IFS= read -r remembered < "$presenter_location_file" || remembered=
        if [[ $remembered == /* && -f "$remembered/.presentation-studio-install" ]]; then
            presenter_install_root=$remembered
        fi
    fi
fi
if [[ $presenter_mode == root ]]; then
    printf '%s\n' "$presenter_install_root"
    exit 0
fi
for presenter_required in bin/presenter bin/presenter-runtime bin/presenter-media-worker launch.sh share/presentation-studio.svg; do
    if [[ ! -f "$presenter_bundle_dir/$presenter_required" ]]; then
        printf 'Incomplete application package: %s\n' "$presenter_required" >&2
        exit 1
    fi
done
for presenter_path in "$presenter_install_root" "$presenter_bin_dir" "$presenter_data_home" "$presenter_desktop_dir"; do
    if [[ "$presenter_path" == *$'\n'* || "$presenter_path" == *$'\r'* ]]; then
        printf '%s\n' 'Installation paths cannot contain line breaks.' >&2; exit 1
    fi
done
if [[ $presenter_install_root != /* || -L $presenter_install_root ]]; then
    echo "Укажите абсолютный путь к папке, а не символьную ссылку." >&2
    exit 1
fi
presenter_install_root=$(realpath -m -- "$presenter_install_root")
if [[ $presenter_install_root == / || $presenter_install_root == "$presenter_bundle_dir" || $presenter_install_root == "$presenter_bundle_dir/"* ]]; then
    echo "Выберите отдельную папку для установки." >&2
    exit 1
fi
presenter_bin_dir=$(realpath -m -- "$presenter_bin_dir")
presenter_data_home=$(realpath -m -- "$presenter_data_home")
for local_component in .presentation-studio-install releases backups; do
    if [[ -L "$presenter_install_root/$local_component" ]]; then
        echo "Недопустимая ссылка в папке установки." >&2
        exit 1
    fi
done
if [[ -e "$presenter_install_root" && ! -f "$presenter_install_root/.presentation-studio-install" ]]; then
    if [[ ! -d "$presenter_install_root" || ! -r "$presenter_install_root" || -n "$(ls -A -- "$presenter_install_root")" ]]; then
        printf 'Папка занята. Выберите пустую папку или установку Ekkya Studio. %s\n' "$presenter_install_root" >&2; exit 1
    fi
fi
if [[ -f "$presenter_install_root/.presentation-studio-install" ]] && ! grep -Eq '^(Ekkya Studio|Presentation Studio) per-user installation v1$' "$presenter_install_root/.presentation-studio-install"; then
    echo "Не удалось подтвердить установку Ekkya Studio." >&2; exit 1
fi
if [[ -e "$presenter_install_root/current" && ! -L "$presenter_install_root/current" ]]; then
    printf '%s\n' 'The existing current release is not a managed symbolic link.' >&2; exit 1
fi
presenter_previous=
if [[ -L "$presenter_install_root/current" ]]; then
    presenter_previous=$(readlink -- "$presenter_install_root/current")
    if [[ ! $presenter_previous =~ ^releases/[A-Za-z0-9_-]+$ || -L "$presenter_install_root/$presenter_previous" ]]; then
        echo "The current link points outside managed releases." >&2; exit 1
    fi
fi
presenter_version() {
    sed -nE 's/^[[:space:]]*"version":[[:space:]]*"([0-9]+\.[0-9]+\.[0-9]+)".*/\1/p' "$1/bundle-manifest.json"
}
presenter_new=$(presenter_version "$presenter_bundle_dir")
[[ -n $presenter_new ]] || { echo 'Invalid application version.' >&2; exit 1; }
presenter_old=
presenter_action=install
if [[ -n $presenter_previous ]]; then
    presenter_old=$(presenter_version "$presenter_install_root/$presenter_previous")
    [[ -n $presenter_old ]] || { echo 'Не удалось проверить версию установки.' >&2; exit 1; }
    if [[ $presenter_old == "$presenter_new" ]]; then
        presenter_action=reinstall
    elif [[ $(printf '%s\n' "$presenter_old" "$presenter_new" | sort -V | tail -1) == "$presenter_old" ]]; then
        echo "Уже установлена более новая версия $presenter_old." >&2; exit 1
    else
        presenter_action=update
    fi
fi
presenter_probe=$presenter_install_root
while [[ ! -e $presenter_probe ]]; do presenter_probe=$(dirname -- "$presenter_probe"); done
if [[ ! -d $presenter_probe || ! -w $presenter_probe || ! -x $presenter_probe ]]; then
    echo 'Нет прав для установки в эту папку.' >&2; exit 1
fi
# The previous release remains available. Use the selected filesystem, even
# when the destination itself has not been created yet.
read -r available_blocks block_size < <(stat -f -c '%a %S' -- "$presenter_probe")
presenter_free=$((available_blocks * block_size))
presenter_required=$(du --apparent-size --block-size=1 -s -- "$presenter_bundle_dir" | cut -f1)
presenter_allocated=$(du --block-size=1 -s -- "$presenter_bundle_dir" | cut -f1)
if ((presenter_required < presenter_allocated)); then presenter_required=$presenter_allocated; fi
presenter_tmp=0
if [[ ${EKKYA_TEMP_BUNDLE:-} == "$presenter_bundle_dir" && $(stat -c %d "$presenter_probe") == "$(stat -c %d "$presenter_bundle_dir")" ]]; then
    presenter_tmp=$presenter_allocated
fi
if [[ $presenter_mode == plan ]]; then
    printf '%s\n' "$presenter_install_root" "$presenter_old" "$presenter_new" "$presenter_action" "$presenter_required" "$presenter_free" "$presenter_tmp"
    exit 0
fi
case "$presenter_action" in
    update) echo "Обновить Ekkya Studio $presenter_old → $presenter_new" ;;
    reinstall) echo "Переустановить Ekkya Studio $presenter_new" ;;
    install) echo "Установить Ekkya Studio $presenter_new" ;;
esac
printf '%s\n' "$presenter_install_root"
printf 'Размер программы %s МиБ · Свободно до запуска %s МиБ · Останется около %s МиБ\n' \
    "$(((presenter_required+1048575)/1048576))" "$(((presenter_free+presenter_tmp)/1048576))" "$(((presenter_free+presenter_tmp-presenter_required)/1048576))"
if ((presenter_free < presenter_required)); then echo 'Недостаточно места для установки.' >&2; exit 1; fi
if [[ $presenter_mode == info ]]; then exit 0; fi
mkdir -p -- "$presenter_install_root/releases" "$presenter_install_root/backups" "$presenter_bin_dir" "$presenter_data_home/applications" "$presenter_data_home/icons/hicolor/scalable/apps"
printf '%s\n' 'Ekkya Studio per-user installation v1' > "$presenter_install_root/.presentation-studio-install"
presenter_release="$(date -u +%Y%m%dT%H%M%SZ)-$$"
presenter_staging=$(mktemp -d "$presenter_install_root/.install-XXXXXX")
trap 'rm -rf -- "$presenter_staging"' EXIT
cp -a -- "$presenter_bundle_dir/." "$presenter_staging/"
chmod u+x -- "$presenter_staging/launch.sh" "$presenter_staging/install.sh" "$presenter_staging/bin/"*
mv -- "$presenter_staging" "$presenter_install_root/releases/$presenter_release"
presenter_launcher="$presenter_bin_dir/presentation-studio"
if [[ -e "$presenter_launcher" || -L "$presenter_launcher" ]]; then
    cp -a -- "$presenter_launcher" "$presenter_install_root/backups/launcher-$presenter_release"
fi
presenter_launcher_temp=$(mktemp "$presenter_bin_dir/.presentation-studio-XXXXXX")
printf '#!/usr/bin/env bash\nexec %q "$@"\n' "$presenter_install_root/current/launch.sh" > "$presenter_launcher_temp"
chmod 755 -- "$presenter_launcher_temp"
mv -T -- "$presenter_launcher_temp" "$presenter_launcher"
# Preserve the previous command for pinned shortcuts and existing scripts.
presenter_alias="$presenter_bin_dir/ekkya-studio"
if [[ ! -e "$presenter_alias" && ! -L "$presenter_alias" ]]; then
    ln -s -- presentation-studio "$presenter_alias"
fi
desktop_escape() {
    local presenter_value=$1
    presenter_value=${presenter_value//\\/\\\\}
    presenter_value=${presenter_value//\"/\\\"}
    presenter_value=${presenter_value//\$/\\\$}
    presenter_value=${presenter_value//\`/\\\`}
    presenter_value=${presenter_value//%/%%}
    # Key-file escaping is decoded before the Exec argument quoting rules.
    presenter_value=${presenter_value//\\/\\\\}
    printf '%s' "$presenter_value"
}
presenter_desktop_file="$presenter_data_home/applications/ru.ekkya.Studio.desktop"
legacy_menu="$presenter_data_home/applications/com.presentationstudio.Presenter.desktop"
if [[ -f "$presenter_desktop_file" ]]; then
    cp -p -- "$presenter_desktop_file" "$presenter_install_root/backups/desktop-$presenter_release"
fi
presenter_menu_temp=$(mktemp "$presenter_data_home/applications/.presentation-studio-XXXXXX.desktop")
presenter_command="$presenter_launcher"
if [[ "$presenter_alias" -ef "$presenter_launcher" ]]; then
    presenter_command="$presenter_alias"
fi
cat > "$presenter_menu_temp" <<EOF
[Desktop Entry]
Version=1.0
Type=Application
Name=Ekkya Studio
Name[ru]=Ekkya Studio
Comment=Live multimedia presentations
Comment[ru]=Мультимедийные презентации для мероприятий
Exec=/usr/bin/env "$(desktop_escape "$presenter_command")"
Icon=ru.ekkya.Studio
Terminal=false
Categories=Office;Presentation;
StartupNotify=true
StartupWMClass=ru.ekkya.Studio
X-PresentationStudio-Managed=true
EOF
if command -v desktop-file-validate >/dev/null 2>&1; then
    desktop-file-validate "$presenter_menu_temp"
fi
chmod 644 -- "$presenter_menu_temp"
install -m 644 -- "$presenter_bundle_dir/share/presentation-studio.svg" "$presenter_data_home/icons/hicolor/scalable/apps/ru.ekkya.Studio.svg"
if [[ -f "$presenter_bundle_dir/share/presentation-studio.png" ]]; then
    mkdir -p -- "$presenter_data_home/icons/hicolor/512x512/apps"
    install -m 644 -- "$presenter_bundle_dir/share/presentation-studio.png" "$presenter_data_home/icons/hicolor/512x512/apps/ru.ekkya.Studio.png"
    legacy_icon="$presenter_data_home/icons/hicolor/256x256/apps/com.presentationstudio.Presenter.png"
    if [[ -f "$legacy_icon" && ! -L "$legacy_icon" && -n "$presenter_previous" ]] && cmp -s -- "$legacy_icon" "$presenter_install_root/$presenter_previous/share/presentation-studio.png"; then
        mv -- "$legacy_icon" "$presenter_install_root/backups/legacy-icon-$presenter_release.png"
    fi
fi
mv -T -- "$presenter_menu_temp" "$presenter_desktop_file"
if [[ -n "$presenter_previous" ]]; then
    ln -s -- "$presenter_previous" "$presenter_install_root/.previous-$$"
    mv -Tf -- "$presenter_install_root/.previous-$$" "$presenter_install_root/previous"
fi
ln -s -- "releases/$presenter_release" "$presenter_install_root/.current-$$"
mv -Tf -- "$presenter_install_root/.current-$$" "$presenter_install_root/current"
mkdir -p -- "$presenter_state_dir"
location_temp=$(mktemp "$presenter_state_dir/.install-location-XXXXXX")
printf '%s\n' "$presenter_install_root" > "$location_temp"
mv -Tf -- "$location_temp" "$presenter_location_file"
if [[ -f "$legacy_menu" && ! -L "$legacy_menu" ]] && grep -qx "X-PresentationStudio-Managed=true" "$legacy_menu"; then
    mv -- "$legacy_menu" "$presenter_install_root/backups/desktop-legacy-$presenter_release"
    # Keep pinned shortcuts and an already active show resolving to Ekkya.
    # NoDisplay prevents a duplicate listing in the application menu.
    sed -e '/^StartupWMClass=/a NoDisplay=true' "$presenter_desktop_file" > "$legacy_menu"
fi
if $presenter_desktop; then
    if [[ -z "$presenter_desktop_dir" ]] && command -v xdg-user-dir >/dev/null 2>&1; then
        presenter_desktop_dir=$(xdg-user-dir DESKTOP 2>/dev/null || true)
    fi
    if [[ -n "$presenter_desktop_dir" && "$presenter_desktop_dir" != "$HOME" ]]; then
        mkdir -p -- "$presenter_desktop_dir"
        if [[ -e "$presenter_desktop_dir/Ekkya Studio.desktop" || -L "$presenter_desktop_dir/Ekkya Studio.desktop" ]]; then
            mv -- "$presenter_desktop_dir/Ekkya Studio.desktop" "$presenter_install_root/backups/ekkya-shortcut-$presenter_release"
        fi
        legacy_shortcut="$presenter_desktop_dir/Presentation Studio.desktop"
        if [[ -f "$legacy_shortcut" && ! -L "$legacy_shortcut" ]] && grep -qx 'X-PresentationStudio-Managed=true' "$legacy_shortcut"; then
            mv -- "$legacy_shortcut" "$presenter_install_root/backups/desktop-shortcut-$presenter_release"
        fi
        install -m 755 -- "$presenter_desktop_file" "$presenter_desktop_dir/Ekkya Studio.desktop"
        if command -v gio >/dev/null 2>&1; then
            gio set "$presenter_desktop_dir/Ekkya Studio.desktop" metadata::trusted true 2>/dev/null || true
        fi
    fi
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$presenter_data_home/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$presenter_data_home/icons/hicolor" >/dev/null 2>&1 || true
fi
if [[ "$presenter_data_home" == "${XDG_DATA_HOME:-$HOME/.local/share}" && -n "${KDE_FULL_SESSION:-}" ]] && command -v kbuildsycoca6 >/dev/null 2>&1; then
    kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
fi
printf 'Installed: %s\nMenu entry: %s\nStart: %s\n' "$presenter_install_root/current" "$presenter_desktop_file" "$presenter_command"
printf '%s\n' 'Existing documents and application settings were preserved. Previous releases remain in releases/.'
