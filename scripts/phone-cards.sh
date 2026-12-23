#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 Zakk Media
#
# Draws the pictures of the phone's library, one for every effect, look,
# transition and preset, into android-native/app/src/main/assets/cards.
#
#   scripts/phone-cards.sh               the missing ones
#   scripts/phone-cards.sh ID [ID ...]   these again
#   scripts/phone-cards.sh all           every one again
#
# Run it after adding an effect or a preset: the window's tests fail while a
# picture is missing. What each kind is shown on is in
# src/crates/concat-host/tests/phone_cards.rs. Needs ffmpeg with libwebp,
# and a GPU or a software Vulkan driver.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/android-native/app/src/main/assets/cards"
drawn="$(mktemp -d)"
trap 'rm -rf "$drawn"' EXIT

(cd "$root/src" && CONCAT_PHONE_CARDS_OUT="$drawn" CONCAT_PHONE_CARDS_ONLY="$*" \
  cargo test -p concat-host --test phone_cards -- --ignored)
for strip in "$drawn"/*.ppm; do
  [ -f "$strip" ] || { echo "nothing to draw"; exit 0; }
  id="$(basename "$strip" .ppm)"
  ffmpeg -v error -y -i "$strip" -c:v libwebp -quality 74 -compression_level 6 "$out/$id.webp"
  echo "drew $id"
done
