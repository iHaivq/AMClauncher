#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT_DIR"

RUN_TEST=false
RUN_RELEASE=false
RUN_PACKAGE=false
RUN_PACKAGER=false

for arg in "$@"; do
  case "$arg" in
    --test) RUN_TEST=true ;;
    --release) RUN_RELEASE=true ;;
    --package) RUN_PACKAGE=true ;;
    --packager) RUN_PACKAGER=true ;;
    -h|--help)
      cat <<'EOF'
Usage: ./build-amc-launcher-linux.sh [--test] [--release] [--package] [--packager]

  --test      Run workspace library tests (cargo test --workspace --lib)
  --release   Build optimized Linux release binary (target/release/oneclient_app)
  --package   Create portable dist/AMC-Launcher-beta-0.7-linux-x86_64.tar.gz
  --packager  Build .deb and .AppImage packages using cargo-packager
EOF
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 1
      ;;
  esac
done

if ! $RUN_TEST && ! $RUN_RELEASE && ! $RUN_PACKAGE && ! $RUN_PACKAGER; then
  RUN_RELEASE=true
  RUN_PACKAGE=true
fi

export SQLX_OFFLINE=true
export AMC_RELEASES_URL="${AMC_RELEASES_URL:-https://github.com/iHaivq/AMClauncher/releases}"

check_linux_deps() {
  if ! command -v pkg-config >/dev/null 2>&1; then
    echo "Warning: pkg-config not found; skipping native library header check." >&2
    return 0
  fi

  local missing=()
  for lib in fontconfig freetype2 xkbcommon dbus-1 gl egl wayland-client x11 openssl; do
    if ! pkg-config --exists "$lib" 2>/dev/null; then
      missing+=("$lib")
    fi
  done

  if (( ${#missing[@]} > 0 )); then
    cat >&2 <<EOF
Missing Linux development libraries (pkg-config): ${missing[*]}
Install them first, for example on Ubuntu/Debian:
  sudo apt-get install -y build-essential pkg-config clang llvm lld cmake ninja-build \\
    libx11-dev libxcursor-dev libxrandr-dev libxi-dev libxkbcommon-dev libxkbcommon-x11-dev \\
    libwayland-dev libgl-dev libegl-dev libfontconfig-dev libfreetype-dev libssl-dev \\
    libdbus-1-dev libsqlite3-dev libdecor-0-plugin-1-cairo
EOF
    exit 1
  fi
}

check_linux_deps

if $RUN_TEST; then
  cargo test --workspace --lib
fi

if $RUN_RELEASE || { $RUN_PACKAGE && [[ ! -x "$ROOT_DIR/target/release/oneclient_app" ]]; }; then
  cargo build -p oneclient_app --release
fi

if $RUN_PACKAGE; then
  ARCH="$(uname -m)"
  VERSION="beta-0.7"
  PKG_NAME="AMC-Launcher-${VERSION}-linux-${ARCH}"
  STAGE_DIR="$(mktemp -d)"
  trap 'rm -rf "$STAGE_DIR"' EXIT

  PKG_ROOT="$STAGE_DIR/$PKG_NAME"
  mkdir -p \
    "$PKG_ROOT/bin" \
    "$PKG_ROOT/share/applications" \
    "$PKG_ROOT/share/icons/hicolor/32x32/apps" \
    "$PKG_ROOT/share/icons/hicolor/64x64/apps" \
    "$PKG_ROOT/share/icons/hicolor/128x128/apps" \
    "$PKG_ROOT/share/icons/hicolor/512x512/apps" \
    "$ROOT_DIR/dist"

  cp "$ROOT_DIR/target/release/oneclient_app" "$PKG_ROOT/bin/oneclient_app"
  chmod 0755 "$PKG_ROOT/bin/oneclient_app"

  cat >"$PKG_ROOT/amc-launcher" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
SELF_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
exec "$SELF_DIR/bin/oneclient_app" "$@"
EOF
  chmod 0755 "$PKG_ROOT/amc-launcher"

  for sz in 32x32 64x64 128x128 512x512; do
    cp "$ROOT_DIR/packages/oneclient_app/icons/${sz}.png" \
      "$PKG_ROOT/share/icons/hicolor/${sz}/apps/oneclient_app.png"
  done

  sed \
    -e 's|{{exec}}|amc-launcher|g' \
    -e 's|{{icon}}|oneclient_app|g' \
    "$ROOT_DIR/packages/oneclient_app/distribution/linux/com.amc.launcher.desktop.template" \
    >"$PKG_ROOT/share/applications/com.amc.launcher.desktop"

  cat >"$PKG_ROOT/install.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail

SELF_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX_BIN="${XDG_BIN_HOME:-$HOME/.local/bin}"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
APP_DIR="$DATA_HOME/amc-launcher"

mkdir -p "$PREFIX_BIN" "$APP_DIR" "$DATA_HOME/applications"
cp "$SELF_DIR/bin/oneclient_app" "$APP_DIR/oneclient_app"
chmod 0755 "$APP_DIR/oneclient_app"
ln -sf "$APP_DIR/oneclient_app" "$PREFIX_BIN/amc-launcher"

for sz in 32x32 64x64 128x128 512x512; do
  mkdir -p "$DATA_HOME/icons/hicolor/${sz}/apps"
  cp "$SELF_DIR/share/icons/hicolor/${sz}/apps/oneclient_app.png" \
    "$DATA_HOME/icons/hicolor/${sz}/apps/oneclient_app.png"
done

sed \
  -e "s|^Exec=.*|Exec=\"$PREFIX_BIN/amc-launcher\" %u|" \
  "$SELF_DIR/share/applications/com.amc.launcher.desktop" \
  >"$DATA_HOME/applications/com.amc.launcher.desktop"

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$DATA_HOME/applications" || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$DATA_HOME/icons/hicolor" || true
fi
if command -v xdg-mime >/dev/null 2>&1; then
  xdg-mime default com.amc.launcher.desktop x-scheme-handler/oneclient || true
fi

echo "Installed AMC Launcher to $PREFIX_BIN/amc-launcher"
echo "Make sure $PREFIX_BIN is in your PATH, or launch AMC Launcher from your application menu."
EOF
  chmod 0755 "$PKG_ROOT/install.sh"

  cat >"$PKG_ROOT/uninstall.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail

PREFIX_BIN="${XDG_BIN_HOME:-$HOME/.local/bin}"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"

rm -f "$PREFIX_BIN/amc-launcher" "$DATA_HOME/applications/com.amc.launcher.desktop"
rm -rf "$DATA_HOME/amc-launcher"
for sz in 32x32 64x64 128x128 512x512; do
  rm -f "$DATA_HOME/icons/hicolor/${sz}/apps/oneclient_app.png"
done
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$DATA_HOME/applications" || true
fi
echo "Uninstalled AMC Launcher."
EOF
  chmod 0755 "$PKG_ROOT/uninstall.sh"

  for doc in README.md LICENSE ATTRIBUTION.md; do
    if [[ -f "$ROOT_DIR/$doc" ]]; then
      cp "$ROOT_DIR/$doc" "$PKG_ROOT/$doc"
    fi
  done

  OUT_TAR="$ROOT_DIR/dist/${PKG_NAME}.tar.gz"
  tar -C "$STAGE_DIR" -czf "$OUT_TAR" "$PKG_NAME"
  echo "Created $OUT_TAR"
fi

if $RUN_PACKAGER; then
  export APPIMAGE_EXTRACT_AND_RUN=1
  mkdir -p "$ROOT_DIR/dist"
  (
    cd "$ROOT_DIR/packages/oneclient_app"
    cargo packager --release --formats deb,appimage --verbose
  )
fi
