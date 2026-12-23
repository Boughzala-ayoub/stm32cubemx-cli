#!/bin/sh
# Installs stm32mx for this user, in ~/.local/bin.
set -eu
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) name=stm32mx-linux-x64 ;;
  Darwin-arm64) name=stm32mx-macos-arm64 ;;
  Darwin-x86_64) name=stm32mx-macos-x64 ;;
  *) echo "There is no ready program for $(uname -s) $(uname -m). Build it: cargo install --git https://github.com/Boughzala-ayoub/stm32cubemx-cli"; exit 1 ;;
esac
dir="$HOME/.local/bin"
base="https://github.com/Boughzala-ayoub/stm32cubemx-cli/releases/latest/download/$name"
mkdir -p "$dir"
curl -fsSL "$base" -o "$dir/stm32mx.new"
want=$(curl -fsSL "$base.sha256" | cut -d' ' -f1)
have=$( (sha256sum "$dir/stm32mx.new" 2>/dev/null || shasum -a 256 "$dir/stm32mx.new") | cut -d' ' -f1)
[ "$want" = "$have" ] || { rm -f "$dir/stm32mx.new"; echo "The download is damaged. Please run the command again."; exit 1; }
chmod +x "$dir/stm32mx.new"
mv "$dir/stm32mx.new" "$dir/stm32mx"
"$dir/stm32mx" install
case ":$PATH:" in
  *":$dir:"*) ;;
  *) echo "The skill knows where the program is. To use it by hand as well, add this line to your shell profile: export PATH=\"\$HOME/.local/bin:\$PATH\"" ;;
esac
