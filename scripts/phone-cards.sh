#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 Zakk Media
#
# Draws the phone library's moving pictures that are missing: one for every
# `overflow.` package and every preset in presets.json that has none under
# android-native/app/src/main/assets/cards. Run it after adding either; the
# window's tests fail while a picture is missing. Needs ffmpeg with libwebp,
# and a GPU or a software Vulkan driver.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/android-native/app/src/main/assets/cards"
drawn="$(mktemp -d)"
trap 'rm -rf "$drawn"' EXIT

(cd "$root/src" && CONCAT_PHONE_CARDS_OUT="$drawn" \
  cargo test -p concat-host --test phone_cards -- --ignored)
for strip in "$drawn"/*.ppm; do
  [ -f "$strip" ] || { echo "no picture is missing"; exit 0; }
  id="$(basename "$strip" .ppm)"
  ffmpeg -v error -y -i "$strip" -c:v libwebp -quality 82 "$out/$id.webp"
  echo "drew $id"
done
