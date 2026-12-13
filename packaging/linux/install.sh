#!/usr/bin/env bash
# Per-user installation. Program releases and desktop integration never share the
# application's document directory. Prior releases remain available for recovery.
set -euo pipefail
presenter_bundle_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
presenter_install_root=${PRESENTER_INSTALL_ROOT:-"$HOME/.local/opt/presentation-studio"}
presenter_bin_dir=${PRESENTER_BIN_DIR:-"$HOME/.local/bin"}
presenter_data_home=${PRESENTER_DATA_HOME:-"${XDG_DATA_HOME:-$HOME/.local/share}"}
presenter_desktop_dir=${PRESENTER_DESKTOP_DIR:-}
presenter_desktop=true
while (($#)); do
    case "$1" in
        --prefix) presenter_install_root=${2:?--prefix requires a directory}; shift 2 ;;
        --no-desktop) presenter_desktop=false; shift ;;
        --help|-h)
            printf '%s\n' 'Presentation Studio — user installation' \
                'Usage: ./install.sh [--prefix PATH] [--no-desktop]' \
                'Installs a menu entry and, when configured, a desktop shortcut.' \
                'Requires no administrator privileges and keeps application data.'
            exit 0 ;;
        *) printf 'Unknown option: %s\n' "$1" >&2; exit 2 ;;
    esac
done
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
presenter_install_root=$(realpath -m -- "$presenter_install_root")
presenter_bin_dir=$(realpath -m -- "$presenter_bin_dir")
presenter_data_home=$(realpath -m -- "$presenter_data_home")
if [[ -e "$presenter_install_root" && ! -f "$presenter_install_root/.presentation-studio-install" ]]; then
    if [[ -n "$(ls -A -- "$presenter_install_root")" ]]; then
        printf 'Refusing to replace an unmanaged directory: %s\n' "$presenter_install_root" >&2; exit 1
    fi
fi
if [[ -e "$presenter_install_root/current" && ! -L "$presenter_install_root/current" ]]; then
    printf '%s\n' 'The existing current release is not a managed symbolic link.' >&2; exit 1
fi
presenter_previous=
if [[ -L "$presenter_install_root/current" ]]; then
    presenter_previous=$(readlink -- "$presenter_install_root/current")
    case "$presenter_previous" in releases/*) ;; *) printf '%s\n' 'The current link points outside managed releases.' >&2; exit 1 ;; esac
fi
mkdir -p -- "$presenter_install_root/releases" "$presenter_install_root/backups" "$presenter_bin_dir" "$presenter_data_home/applications" "$presenter_data_home/icons/hicolor/scalable/apps"
printf '%s\n' 'Presentation Studio per-user installation v1' > "$presenter_install_root/.presentation-studio-install"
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
presenter_desktop_file="$presenter_data_home/applications/com.presentationstudio.Presenter.desktop"
if [[ -f "$presenter_desktop_file" ]]; then
    cp -p -- "$presenter_desktop_file" "$presenter_install_root/backups/desktop-$presenter_release"
fi
presenter_menu_temp=$(mktemp "$presenter_data_home/applications/.presentation-studio-XXXXXX.desktop")
cat > "$presenter_menu_temp" <<EOF
[Desktop Entry]
Version=1.0
Type=Application
Name=Presentation Studio
Name[ru]=Presentation Studio
Comment=Live multimedia presentations
Comment[ru]=Мультимедийные презентации для мероприятий
Exec=/usr/bin/env "$(desktop_escape "$presenter_launcher")"
Icon=com.presentationstudio.Presenter
Terminal=false
Categories=Office;Presentation;
StartupNotify=true
StartupWMClass=com.presentationstudio.Presenter
X-PresentationStudio-Managed=true
EOF
if command -v desktop-file-validate >/dev/null 2>&1; then
    desktop-file-validate "$presenter_menu_temp"
fi
chmod 644 -- "$presenter_menu_temp"
install -m 644 -- "$presenter_bundle_dir/share/presentation-studio.svg" "$presenter_data_home/icons/hicolor/scalable/apps/com.presentationstudio.Presenter.svg"
if [[ -f "$presenter_bundle_dir/share/presentation-studio.png" ]]; then
    mkdir -p -- "$presenter_data_home/icons/hicolor/256x256/apps"
    install -m 644 -- "$presenter_bundle_dir/share/presentation-studio.png" "$presenter_data_home/icons/hicolor/256x256/apps/com.presentationstudio.Presenter.png"
fi
mv -T -- "$presenter_menu_temp" "$presenter_desktop_file"
if [[ -n "$presenter_previous" ]]; then
    ln -s -- "$presenter_previous" "$presenter_install_root/.previous-$$"
    mv -Tf -- "$presenter_install_root/.previous-$$" "$presenter_install_root/previous"
fi
ln -s -- "releases/$presenter_release" "$presenter_install_root/.current-$$"
mv -Tf -- "$presenter_install_root/.current-$$" "$presenter_install_root/current"
if $presenter_desktop; then
    if [[ -z "$presenter_desktop_dir" ]] && command -v xdg-user-dir >/dev/null 2>&1; then
        presenter_desktop_dir=$(xdg-user-dir DESKTOP 2>/dev/null || true)
    fi
    if [[ -n "$presenter_desktop_dir" && "$presenter_desktop_dir" != "$HOME" ]]; then
        mkdir -p -- "$presenter_desktop_dir"
        install -m 755 -- "$presenter_desktop_file" "$presenter_desktop_dir/Presentation Studio.desktop"
        if command -v gio >/dev/null 2>&1; then
            gio set "$presenter_desktop_dir/Presentation Studio.desktop" metadata::trusted true 2>/dev/null || true
        fi
    fi
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$presenter_data_home/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$presenter_data_home/icons/hicolor" >/dev/null 2>&1 || true
fi
printf 'Installed: %s\nMenu entry: %s\nStart: %s\n' "$presenter_install_root/current" "$presenter_desktop_file" "$presenter_launcher"
printf '%s\n' 'Existing documents and application settings were preserved. Previous releases remain in releases/.'
