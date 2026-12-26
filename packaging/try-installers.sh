#!/usr/bin/env bash
# Installs what installers.sh made, starts the program from where it lands, and removes it again.
# Only for a throwaway machine such as the one in CI: it changes the installed programs.
set -euo pipefail
cd "$(dirname "$0")/.."
name=$(sed -n 's/^name = "\(.*\)"/\1/p' Cargo.toml | head -1)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)

user_path() {
    powershell -NoProfile -Command "[Environment]::GetEnvironmentVariable('Path', 'User')"
}

case "$(uname)" in
    Darwin)
        image="dist/$name-$version-universal-apple-darwin.dmg"
        if [ ! -f "$image" ]; then
            echo "$name has no window, so it has no disk image"
            exit 0
        fi
        volume=$(mktemp -d)
        hdiutil attach -quiet -nobrowse -readonly -mountpoint "$volume" "$image"
        app=$(basename "$volume"/*.app)
        "$volume/$app/Contents/MacOS/$name" --version | grep -F "$version"
        test "$(readlink "$volume/Applications")" = /Applications
        hdiutil detach -quiet "$volume"
        ;;
    Linux)
        sudo apt-get update -qq
        sudo apt-get install -y -qq "./dist/${name}_${version}_amd64.deb" > /dev/null
        "/usr/bin/$name" --version | grep -F "$version"
        sudo apt-get remove -y -qq "$name" > /dev/null
        test ! -e "/usr/bin/$name"
        ;;
    *)
        setup="dist/$name-$version-x86_64-pc-windows-msvc-setup.exe"
        installed="$(cygpath "$LOCALAPPDATA")/Programs/$name"
        path_before=$(user_path | tr -d '\r')
        # Twice, because an update must not add the folder to PATH again.
        for _ in 1 2; do
            MSYS2_ARG_CONV_EXCL='*' "$setup" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
        done
        "$installed/$name.exe" --version | grep -F "$version"
        echo "PATH must name the program once"
        test "$(user_path | tr -d '\r' | tr ';' '\n' | grep -c "Programs.$name\$")" = 1
        echo "removing it"
        MSYS2_ARG_CONV_EXCL='*' "$installed/unins000.exe" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
        # The uninstaller goes on in a copy of itself after it returns.
        for _ in $(seq 30); do
            [ -e "$installed/$name.exe" ] || break
            sleep 1
        done
        test ! -e "$installed/$name.exe"
        sleep 2
        path_after=$(user_path | tr -d '\r')
        printf 'PATH before: %s\nPATH after:  %s\n' "$path_before" "$path_after"
        # Only an empty entry at the end may be gone.
        test "${path_after%;}" = "${path_before%;}"
        ;;
esac
echo "installed, started and removed $name $version"
