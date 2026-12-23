#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 Zakk Media
#
# OverFlow's disk image, made on one's own Apple silicon Mac: the steps of
# .github/workflows/mac-app.yml, for when GitHub has no Mac to give.
#
#   bash <(curl -fsSL https://raw.githubusercontent.com/kordkxx-ux/Concat/team-app/scripts/mac-build.sh)
#
# Everything lives in ~/OverFlow-build, Rust included, and that folder can
# be deleted afterwards. The one thing put elsewhere is a few Homebrew
# packages. Run again, it goes on from where it stopped. Never as root.
set -euo pipefail

root=$HOME/OverFlow-build
mkdir -p "$root"
cd "$root"
log=$root/build.log
exec > >(tee "$log") 2>&1

step() { printf '\n=== %s  [%s]\n' "$*" "$(date +%H:%M:%S)"; }
stop() { printf '\nОСТАНОВКА: %s\n' "$*"; exit 1; }
trap 'code=$?; if [ $code -ne 0 ]; then printf "\nНЕ ВЫШЛО (код %s). Лог: %s\n" "$code" "$log"; fi; sleep 1' EXIT

step "Проверяю Mac"
sw_vers
uname -m
[ "$(id -u)" -ne 0 ] || stop "запусти без sudo"
[ "$(uname -m)" = arm64 ] || stop "нужен Mac на Apple silicon, а Терминал не под Rosetta"
free=$(df -g "$HOME" | awk 'NR==2 { print $4 }')
echo "свободно: ${free} ГБ"
[ "$free" -ge 20 ] || stop "нужно хотя бы 20 ГБ свободного места"
if ! xcode-select -p >/dev/null 2>&1; then
  xcode-select --install || true
  stop "поставь инструменты Apple в открывшемся окне и запусти команду ещё раз"
fi
xcrun clang --version || stop "инструменты Apple не готовы; их ответ строкой выше"
[ -x /opt/homebrew/bin/brew ] || stop "нет Homebrew. Поставь его с https://brew.sh и запусти команду ещё раз"
eval "$(/opt/homebrew/bin/brew shellenv)"

# No sleep while it builds.
caffeinate -i -w $$ &

step "Библиотеки Homebrew"
export HOMEBREW_NO_INSTALL_UPGRADE=1 HOMEBREW_NO_INSTALL_CLEANUP=1 HOMEBREW_NO_ENV_HINTS=1
brew install cmake dylibbundler pkgconf libvpx svt-av1 opus dav1d

step "Код OverFlow"
if [ -d Concat/.git ]; then
  git -C Concat fetch --depth 1 origin team-app
  git -C Concat reset --hard FETCH_HEAD
else
  git clone --depth 1 -b team-app https://github.com/kordkxx-ux/Concat.git Concat
fi
cd Concat
git log -1 --format='%h %s'
version=$(sed -n 's/^version = "\(.*\)"/\1/p' src/Cargo.toml | head -1)
channel=$(sed -n 's/^channel = "\(.*\)"/\1/p' src/rust-toolchain.toml)

step "Rust $channel"
export RUSTUP_HOME=$root/rustup CARGO_HOME=$root/cargo
export PATH=$CARGO_HOME/bin:$PATH
if [ ! -x "$CARGO_HOME/bin/rustup" ]; then
  curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs -o "$root/rustup-init.sh"
  sh "$root/rustup-init.sh" -y --no-modify-path --profile minimal --default-toolchain "$channel"
fi
rustup toolchain install "$channel" --profile minimal
export RUSTUP_TOOLCHAIN=$channel

export MACOSX_DEPLOYMENT_TARGET=12.0 GGML_NATIVE=OFF CARGO_TERM_COLOR=never
export CARGO_PROFILE_APP_LTO=thin CARGO_PROFILE_APP_CODEGEN_UNITS=16
# macOS 27 does not load a stripped macro library (rust-lang/rust#157750);
# they are not in the app, so nothing is lost by leaving them whole.
export CARGO_PROFILE_APP_BUILD_OVERRIDE_STRIP=none
target=aarch64-apple-darwin

step "FFmpeg"
ffmpeg=$PWD/src/vendor/ffmpeg/macos
[ -f "$ffmpeg/.done" ] || { src/scripts/ffmpeg-macos.sh "$ffmpeg" > "$root/ffmpeg.log" 2>&1 || { tail -40 "$root/ffmpeg.log"; stop "FFmpeg не собрался"; }; touch "$ffmpeg/.done"; }
export FFMPEG_DIR=$ffmpeg
RUSTFLAGS="-C link-arg=$(xcrun clang --print-file-name=libclang_rt.osx.a)"
export RUSTFLAGS

step "Сборка OverFlow (самое долгое)"
(cd src && cargo build --profile app -p concat --target $target)

step "Приложение"
work=$root/bundle
rm -rf "$work"
mkdir -p "$work/image"
app=$work/OverFlow.app
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$app/Contents/Frameworks"
cp "src/target/$target/app/concat" "$app/Contents/MacOS/OverFlow"
cp LICENSE THIRD_PARTY_NOTICES.md "$app/Contents/Resources/"
iconset=$work/OverFlow.iconset
mkdir "$iconset"
for size in 16 32 128 256 512; do
  sips -z $size $size assets/icons/overflow_mac_1024.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
  sips -z $((size * 2)) $((size * 2)) assets/icons/overflow_mac_1024.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/OverFlow.icns"
dylibbundler -od -b -x "$app/Contents/MacOS/OverFlow" -d "$app/Contents/Frameworks" -p @executable_path/../Frameworks </dev/null

# Homebrew's libraries are built for the macOS they were installed on, so
# the app says the newest any of its files needs, and not a floor it would
# fall over on.
least=$MACOSX_DEPLOYMENT_TARGET
for file in "$app/Contents/MacOS/OverFlow" "$app"/Contents/Frameworks/*.dylib; do
  own=$(otool -l "$file" | awk '/LC_BUILD_VERSION/ { b = 1 } b && $1 == "minos" { print $2; exit }')
  [ -z "$own" ] || least=$(printf '%s\n%s\n' "$least" "$own" | sort -V | tail -1)
done
echo "работает с macOS $least"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>OverFlow</string>
  <key>CFBundleDisplayName</key><string>OverFlow</string>
  <key>CFBundleIdentifier</key><string>media.zykhor.overflow</string>
  <key>CFBundleVersion</key><string>${version}</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>CFBundleExecutable</key><string>OverFlow</string>
  <key>CFBundleIconFile</key><string>OverFlow</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>${least}</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.video</string>
  <key>NSHumanReadableCopyright</key><string>A modified version of Concat by Jareer Abdullah. AGPL-3.0-or-later.</string>
  <key>NSMicrophoneUsageDescription</key><string>OverFlow records voiceovers from your microphone.</string>
</dict>
</plist>
PLIST
scripts/ci/check-min-os.sh "$app" "$least"
xattr -cr "$app"
codesign --force --deep -s - "$app"

step "Проверка: запускается и экспортирует"
scripts/ci/smoke-macos.sh "$app"

step "DMG"
cp -R "$app" "$work/image/"
ln -s /Applications "$work/image/Applications"
dmg=$root/OverFlow-$version-macos-arm64.dmg
for attempt in 1 2 3 4 5; do
  hdiutil create -volname OverFlow -srcfolder "$work/image" -ov -format UDZO "$dmg" && break
  [ "$attempt" = 5 ] && stop "hdiutil не сделал образ"
  sleep $((attempt * 5))
done
hdiutil verify "$dmg"
shasum -a 256 "$dmg"
ls -lh "$dmg"
printf '\nГОТОВО: %s\n' "$dmg"
open -R "$dmg" || true
