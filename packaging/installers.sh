#!/usr/bin/env bash
# Turns the folder that package.sh left in dist/ into something a user can open and install:
# a disk image for the Mac app, a setup program for Windows, a package for Debian and Ubuntu.
set -euo pipefail
cd "$(dirname "$0")/.."

name=$(sed -n 's/^name = "\(.*\)"/\1/p' Cargo.toml | head -1)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# The name that people read. Commands and file names use the short one.
display_name="Tracelanes"
summary=$(sed -n 's/^description = "\(.*\)"/\1/p' Cargo.toml | head -1)
has_window=false
if [ -f packaging/macos/Info.plist ]; then
    has_window=true
fi

make_disk_image() {
    local folder="dist/$name-$version-universal-apple-darwin" content
    # A command line tool has nothing to drag into the Applications folder.
    [ -d "$folder/$display_name.app" ] || return 0
    content=$(mktemp -d)
    ditto "$folder/$display_name.app" "$content/$display_name.app"
    ln -s /Applications "$content/Applications"
    hdiutil create -quiet -ov -volname "$display_name $version" -srcfolder "$content" -fs HFS+ -format UDZO "$folder.dmg"
    rm -r "$content"
    if [ -n "${SIGN_IDENTITY:-}" ]; then
        codesign --force --timestamp --sign "$SIGN_IDENTITY" "$folder.dmg"
    fi
    echo "$folder.dmg"
}

make_setup_program() {
    local licences=(LICENSE*)
    export APP_LICENCE="${licences[${#licences[@]} - 1]}" APP_DISPLAY_NAME="$display_name"
    export APP_NAME="$name" APP_VERSION="$version" APP_FOLDER="$name-$version-x86_64-pc-windows-msvc"
    export APP_WINDOW="" APP_ARGUMENTS=""
    if $has_window; then
        APP_WINDOW=yes
        # The Start menu opens the window with the same arguments as the menu of a Linux desktop.
        APP_ARGUMENTS=$(sed -n "s/^Exec=$name *//p" packaging/linux/*.desktop | sed 's/ *%[fFuU]$//')
    fi
    "/c/Program Files (x86)/Inno Setup 6/ISCC.exe" -Q packaging/windows/setup.iss
    echo "dist/$APP_FOLDER-setup.exe"
}

make_debian_package() {
    local folder="dist/$name-$version-x86_64-unknown-linux-gnu" root work depends package
    package="dist/${name}_${version}_amd64.deb"
    work=$(mktemp -d)
    root="$work/root"
    install -Dm755 "$folder/$name" "$root/usr/bin/$name"
    install -d "$root/usr/share/doc/$name"
    cat LICENSE* > "$root/usr/share/doc/$name/copyright"
    chmod 644 "$root/usr/share/doc/$name/copyright"
    install -Dm644 -t "$root/usr/share/doc/$name" THIRD_PARTY_LICENSES.txt README*.md CHANGELOG.md
    # dpkg-shlibdeps only works beside a debian/control file.
    mkdir "$work/debian"
    touch "$work/debian/control"
    depends=$(cd "$work" && dpkg-shlibdeps -O "root/usr/bin/$name" | sed 's/^shlibs:Depends=//')
    if $has_window; then
        install -Dm644 -t "$root/usr/share/applications" packaging/linux/*.desktop
        install -Dm644 assets/logo/logo.svg "$root/usr/share/icons/hicolor/scalable/apps/$name.svg"
        # The window loads these at run time, so the program file does not name them.
        depends+=", libxkbcommon-x11-0, libvulkan1, mesa-vulkan-drivers"
    fi
    mkdir "$root/DEBIAN"
    cat > "$root/DEBIAN/control" <<EOF
Package: $name
Version: $version
Architecture: amd64
Maintainer: 0furkancolak <76902036+0furkancolak@users.noreply.github.com>
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: $depends
Section: utils
Priority: optional
Homepage: https://$name.nafru.com/en/
Description: $summary
EOF
    chmod -R u=rwX,go=rX "$root"
    dpkg-deb --root-owner-group --build "$root" "$package" > /dev/null
    rm -r "$work"
    echo "$package"
}

case "$(uname)" in
    Darwin) make_disk_image ;;
    Linux) make_debian_package ;;
    *) make_setup_program ;;
esac
