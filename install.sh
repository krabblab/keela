#!/usr/bin/env sh
# Installs Keela from a release, after checking what it downloaded against its checksum.
set -eu

# The copy in a release names that release here.
stamp=''

usage() {
    printf '%s\n' \
        'Usage: install.sh' \
        'Install Keela from a release, or replace an installed one.' \
        '' \
        'Environment:' \
        '  KEELA_VERSION       Another version than the latest, such as 0.1.0' \
        '  KEELA_PREFIX        Where its bin folder is, instead of ~/.local' \
        '  KEELA_RELEASE_BASE  Another address of the release files, https:// or file://'
}

die() {
    printf '[ERROR] %s\n' "$*" >&2
    exit 2
}

info() {
    printf '[INFO] %s\n' "$*"
}

# What a shell runs while it still downloads could end in the middle, so all of it is a function.
main() {
    case "$#:${1:-}" in
        0:) ;;

        1:--help | 1:-h)
            usage
            exit 0
            ;;

        *)
            usage >&2
            exit 2
            ;;
    esac

    for command in awk chmod cp curl mkdir mktemp mv rm tar uname; do
        command -v "$command" >/dev/null 2>&1 || die "The $command command is required."
    done

    if command -v sha256sum >/dev/null 2>&1; then
        sum='sha256sum'
    elif command -v shasum >/dev/null 2>&1; then
        sum='shasum -a 256'
    else
        die 'The sha256sum or shasum command is required.'
    fi

    system=$(system_name)
    prefix=$(prefix_path)

    # It goes into PATH, where a path that depends on the folder would find other programs.
    case "$prefix" in
        /*) ;;
        *) die "KEELA_PREFIX has to be a full path, and '$prefix' is not." ;;
    esac

    bin="$prefix/bin"
    releases=https://github.com/krabblab/keela/releases

    version=${KEELA_VERSION:-$stamp}
    version=${version#v}
    [ -z "$version" ] || check_version "$version"

    if [ -n "${KEELA_RELEASE_BASE:-}" ]; then
        base=${KEELA_RELEASE_BASE%/}
    elif [ -n "$version" ]; then
        base="$releases/download/v$version"
    else
        base="$releases/latest/download"
    fi

    case "$base" in
        https://* | file://*) ;;
        *) die 'KEELA_RELEASE_BASE must begin with https:// or file://.' ;;
    esac

    # Nobody loses another program that has the same name.
    if [ -e "$bin/keela" ]; then
        case "$("$bin/keela" version 2>/dev/null </dev/null || true)" in
            'keela '[0-9]*) ;;
            *) die "$bin/keela does not answer as Keela. Remove it, or choose another KEELA_PREFIX." ;;
        esac
        replaces=1
    else
        replaces=''

        for name in keela-runtime keela-plugins; do
            [ ! -e "$bin/$name" ] ||
                die "$bin/$name has no Keela beside it. Remove it, or choose another KEELA_PREFIX."
        done
    fi

    folder=$(mktemp -d)
    is_placing=''
    trap clean EXIT
    trap 'exit 130' INT TERM HUP

    download SHA256SUMS ||
        die "Cannot download $base/SHA256SUMS. Check the connection, and the version if you chose one."

    # The latest release says itself which version it is.
    if [ -z "$version" ]; then
        version=$(awk -v end="-$system.tar.gz" '
            index($2, "keela-v") == 1 && substr($2, length($2) - length(end) + 1) == end {
                print substr($2, 8, length($2) - 7 - length(end))
                exit
            }' "$folder/SHA256SUMS")

        [ -n "$version" ] || die "This release has no Keela for $system."
        check_version "$version"
    fi

    name="keela-v$version-$system"
    archive="$name.tar.gz"
    expected=$(awk -v archive="$archive" '$2 == archive { print $1; exit }' "$folder/SHA256SUMS")
    [ -n "$expected" ] || die "This release has no $archive."

    info "Downloading $archive."
    download "$archive" || die "Cannot download $base/$archive."

    # The command can have an option of its own.
    # shellcheck disable=SC2086
    actual=$($sum "$folder/$archive" | awk '{ print $1 }')

    [ "$actual" = "$expected" ] ||
        die "$archive is not the file that was released, so nothing was installed. Try again."

    tar -xzf "$folder/$archive" -C "$folder"
    mkdir -p "$bin"

    place

    info "Installed Keela $version in $bin."
    [ -z "$replaces" ] || info 'See which plugins have a new version with: keela target list'
    explain_path
}

system_name() {
    case "$(uname -s)" in
        Linux) kernel=linux ;;
        Darwin) kernel=macos ;;
        *) die 'This installs Keela on Linux and macOS. On Windows, use install.ps1.' ;;
    esac

    case "$(uname -m)" in
        x86_64 | amd64) processor=x86_64 ;;
        aarch64 | arm64) processor=aarch64 ;;
        *) die "Keela has no build for the processor $(uname -m)." ;;
    esac

    # A shell that macOS translates sees the wrong processor.
    if [ "$kernel" = macos ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || true)" = 1 ]; then
        processor=aarch64
    fi

    # It is built with the C library that most distributions have, and Alpine has another.
    if [ "$kernel" = linux ] && ldd --version 2>&1 | grep -qi musl; then
        die 'Keela needs glibc 2.28 or newer, which this system does not have.'
    fi

    printf '%s-%s\n' "$kernel" "$processor"
}

prefix_path() {
    if [ -n "${KEELA_PREFIX:-}" ]; then
        printf '%s\n' "$KEELA_PREFIX"
    elif [ -n "${HOME:-}" ]; then
        printf '%s\n' "$HOME/.local"
    else
        die 'HOME is not set. Say where Keela goes with KEELA_PREFIX.'
    fi
}

check_version() {
    printf '%s\n' "$1" | awk '
        /^[0-9]+\.[0-9]+\.[0-9]+(-rc\.[0-9]+)?$/ { valid = 1 }
        END { exit !(valid && NR == 1) }' ||
        die "'$1' is no version of Keela. Use one such as 0.1.0."
}

download() {
    curl --fail --silent --show-error --location --retry 3 --connect-timeout 10 --max-time 300 --proto-redir =https \
        "$base/$1" --output "$folder/$1"
}

# Everything is copied before anything gets its name, so a full disk leaves what was there. A move replaces a
# program at once, also while it runs. A folder cannot be replaced like that, so the old one steps aside first.
# Keela itself comes last: as long as its copy waits, the old one is in use.
place() {
    new="$bin/.keela.$$.new"
    new_runtime="$bin/.keela-runtime.$$.new"
    new_plugins="$bin/.keela-plugins.$$.new"
    old_runtime="$bin/.keela-runtime.$$.old"
    old_plugins="$bin/.keela-plugins.$$.old"
    is_placing=1

    {
        cp "$folder/$name/keela" "$new" && chmod 755 "$new" &&
            cp "$folder/$name/keela-runtime" "$new_runtime" && chmod 755 "$new_runtime" &&
            cp -R "$folder/$name/keela-plugins" "$new_plugins" && chmod -R u=rwX,go=rX "$new_plugins" &&
            { [ ! -e "$bin/keela-runtime" ] || cp -p "$bin/keela-runtime" "$old_runtime"; } &&
            { [ ! -e "$bin/keela-plugins" ] || mv "$bin/keela-plugins" "$old_plugins"; } &&
            mv "$new_plugins" "$bin/keela-plugins" &&
            mv -f "$new_runtime" "$bin/keela-runtime" && mv -f "$new" "$bin/keela"
    } || die "Cannot write to $bin. Check the space on the disk and who owns the folder, then try again."
}

# However the installer ends, an old Keela that is still in use gets what belongs to it back. What cannot be put
# back stays under its other name.
clean() {
    trap '' INT TERM HUP

    if [ -n "$is_placing" ]; then
        if [ -e "$new" ]; then
            # Until the new one took its place, the real one is untouched, and this copy can be half of it.
            if [ -e "$new_runtime" ]; then
                rm -f "$old_runtime" || true
            elif [ -e "$old_runtime" ]; then
                mv -f "$old_runtime" "$bin/keela-runtime" || true
            fi

            [ ! -e "$old_plugins" ] || { rm -rf "$bin/keela-plugins" && mv "$old_plugins" "$bin/keela-plugins"; } || true
        else
            rm -rf "$old_runtime" "$old_plugins" || true
        fi

        rm -rf "$new" "$new_runtime" "$new_plugins" || true
        [ -e "$bin/keela" ] || rm -rf "$bin/keela-runtime" "$bin/keela-plugins" || true
    fi

    rm -rf "$folder"
}

explain_path() {
    case ":${PATH:-}:" in
        *":$bin:"*) return ;;
    esac

    line="export PATH=\"$bin:\$PATH\""

    # The files are named for people, who know them by these names.
    # shellcheck disable=SC2088
    case "${SHELL:-}" in
        */zsh) profile='~/.zshrc' ;;
        */fish) profile='~/.config/fish/config.fish' line="fish_add_path \"$bin\"" ;;
        # The terminal of macOS starts bash in a way that reads only this file.
        */bash) [ "$(uname -s)" = Darwin ] && profile='~/.bash_profile' || profile='~/.bashrc' ;;
        *) profile='~/.profile' ;;
    esac

    info "Add this line to $profile, then open a new terminal:"
    printf '%s\n' "$line"
}

main "$@"
