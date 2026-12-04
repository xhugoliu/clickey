#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 1 || ! $1 =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    printf 'Usage: %s <version>\n' "${0##*/}" >&2
    exit 1
fi

if [[ $(uname -s) != Linux || $(uname -m) != x86_64 ]]; then
    printf 'The Linux x64 archive must be packaged on x86_64 Linux.\n' >&2
    exit 1
fi

project_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
binary="$project_dir/src-tauri/target/release/clickey"
if [[ ! -x "$binary" ]]; then
    printf 'Clickey executable not found at %s\n' "$binary" >&2
    exit 1
fi

package_name="Clickey_${1}_linux_x64"
output_dir="$project_dir/release-assets"
uuid=clickey@xhugoliu
extension_source="$project_dir/linux/gnome-shell/$uuid"
icon_source="$project_dir/src-tauri/icons"

mkdir -p -- "$output_dir"
staging_dir=$(mktemp -d "$output_dir/.clickey-linux.XXXXXX")
trap 'rm -rf -- "$staging_dir"' EXIT
package_dir="$staging_dir/$package_name"
extension_dir="$package_dir/gnome-shell/extensions/$uuid"

install -d "$extension_dir" "$package_dir/icons"
install -m 755 "$binary" "$package_dir/clickey"
install -m 755 "$project_dir/scripts/install-gnome.sh" "$package_dir/"
install -m 644 "$project_dir/LICENSE" "$package_dir/"
install -m 644 "$extension_source/"*.js "$extension_source/metadata.json" "$extension_dir/"
install -m 644 "$icon_source/"tray-{active,paused}.png "$extension_dir/"
install -m 644 "$icon_source/128x128.png" "$package_dir/icons/com.xhugoliu.clickey.png"

archive_name="$package_name.tar.gz"
tar -czf "$staging_dir/$archive_name" -C "$staging_dir" "$package_name"
mv -f -- "$staging_dir/$archive_name" "$output_dir/$archive_name"
printf 'Created %s\n' "$output_dir/$archive_name"
