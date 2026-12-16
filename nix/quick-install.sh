# Quick install for people who do not want to edit their flake:
#
#   nix run github:gotoel/nixos-update-notifier#install
#   nix run github:gotoel/nixos-update-notifier#uninstall
#
# install: puts the notifier in the user's Nix profile, writes a config pointing at their
# NixOS flake, and starts it with the desktop (a systemd user service, or an autostart
# entry on desktops that do not start graphical-session.target). Running it again updates.
# uninstall: undoes all of that and keeps the config file.
#
# Options for install: --flake DIR  --host NAME  (skip the questions)
#
# Wrapped by nix/quick-install.nix (writeShellApplication: strict mode, shellcheck).

REF="${NUN_INSTALL_REF:-github:gotoel/nixos-update-notifier}"
NAME="nixos-update-notifier"
MARK="# Written by the nixos-update-notifier quick install."
CFG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}"
CONFIG="$CFG_DIR/$NAME/config.toml"
UNIT="$CFG_DIR/systemd/user/$NAME.service"
AUTOSTART="$CFG_DIR/autostart/$NAME.desktop"

say() { printf '%s\n' "$*"; }
step() { printf '\n\033[1m%s\033[0m\n' "$*"; }
die() {
  printf '\n\033[1;31mStopped:\033[0m %s\n' "$*" >&2
  exit 1
}

ask() { # ask "question" default -> answer on stdout
  local answer=""
  if [ -r /dev/tty ]; then
    printf '%s [%s]: ' "$1" "$2" >/dev/tty
    read -r answer </dev/tty || true
  fi
  printf '%s' "${answer:-$2}"
}

profile_bin() {
  local d
  for d in "${XDG_STATE_HOME:-$HOME/.local/state}/nix/profile/bin" "$HOME/.nix-profile/bin"; do
    if [ -x "$d/$NAME" ]; then
      printf '%s' "$d"
      return 0
    fi
  done
  return 1
}

# Name of our element in `nix profile list`, if it is there.
profile_element() {
  nix profile list --json 2>/dev/null |
    jq -r '.elements | keys[] | select(test("nixos-update-notifier"))' | head -n1
}

hosts_in() { # hosts_in DIR -> nixosConfigurations names, one per line
  local dir=$1 out
  out=$(nix eval --json "$dir#nixosConfigurations" --apply builtins.attrNames 2>/dev/null) ||
    out=$(nix eval --json "path:$dir#nixosConfigurations" --apply builtins.attrNames 2>/dev/null) ||
    return 1
  jq -r '.[]' <<<"$out"
}

managed_elsewhere() {
  if [ -L "$UNIT" ] || [ -L "$CONFIG" ]; then
    die "$NAME is already set up another way (Home Manager or NixOS config).
Turn it off there first, or keep using that setup."
  fi
  if [ -f "$UNIT" ] && ! grep -qF "$MARK" "$UNIT"; then
    die "$UNIT exists and was not written by this installer. Remove it first."
  fi
}

stop_running() {
  systemctl --user disable --now "$NAME.service" >/dev/null 2>&1 || true
  pkill -u "$(id -u)" -f "/\.?$NAME(-wrapped)? run\$" 2>/dev/null || true
}

do_install() {
  local flake="" host=""
  while [ $# -gt 0 ]; do
    case "$1" in
    --flake) flake=${2:-}; shift 2 ;;
    --host) host=${2:-}; shift 2 ;;
    *) die "unknown option $1 (use --flake DIR and --host NAME)" ;;
    esac
  done

  [ -e /etc/NIXOS ] || die "this is for NixOS only."
  [ "$(id -u)" -ne 0 ] || die "run this as your normal user, not root (it asks for your password when it installs updates)."
  managed_elsewhere

  step "1/4  Finding your NixOS flake"
  if [ -z "$flake" ]; then
    local cands=() d real seen=" "
    for d in /etc/nixos "$HOME/nixos" "$HOME/.config/nixos" "$HOME/nixos-config" "$HOME/.nixos" "$HOME/dotfiles" "$HOME/.dotfiles"; do
      [ -f "$d/flake.nix" ] || continue
      real=$(realpath "$d")
      case "$seen" in *" $real "*) continue ;; esac
      seen="$seen$real "
      cands+=("$real")
    done
    if [ ${#cands[@]} -eq 0 ]; then
      flake=$(ask "Folder of your NixOS flake (the one with flake.nix)" "")
    elif [ ${#cands[@]} -eq 1 ]; then
      flake=${cands[0]}
    else
      say "Found more than one:"
      printf '  %s\n' "${cands[@]}"
      flake=$(ask "Which one" "${cands[0]}")
    fi
  fi
  [ -n "$flake" ] || die "no flake folder given. Run again with --flake /path/to/your/flake"
  flake=$(realpath "$flake" 2>/dev/null) || die "no such folder: $flake"
  [ -f "$flake/flake.nix" ] || die "no flake.nix in $flake. This notifier works with flake-based NixOS only."
  say "Using $flake"

  if [ ! -w "$flake" ] || { [ -e "$flake/flake.lock" ] && [ ! -w "$flake/flake.lock" ]; }; then
    die "$flake is not writable by you. The notifier saves the updated flake.lock itself
before it asks for your password, so the flake has to live in a folder you own.
One way to do that:
  sudo cp -r $flake ~/nixos && sudo chown -R $(id -un): ~/nixos
then rebuild once with: sudo nixos-rebuild switch --flake ~/nixos
and run this installer again."
  fi

  step "2/4  Finding this computer in it"
  local hosts
  hosts=$(hosts_in "$flake") || die "could not read nixosConfigurations from $flake (try: nix eval $flake#nixosConfigurations --apply builtins.attrNames)"
  [ -n "$hosts" ] || die "$flake has no nixosConfigurations."
  if [ -z "$host" ]; then
    local me
    me=$(cat /proc/sys/kernel/hostname)
    if grep -qxF "$me" <<<"$hosts"; then
      host=$me
    elif [ "$(wc -l <<<"$hosts")" -eq 1 ]; then
      host=$hosts
    else
      say "Configurations in this flake:"
      while IFS= read -r h; do say "  $h"; done <<<"$hosts"
      host=$(ask "Which one is this computer" "$(head -n1 <<<"$hosts")")
    fi
  fi
  grep -qxF "$host" <<<"$hosts" || die "no nixosConfigurations.$host in $flake."
  say "Using $host"

  step "3/4  Installing the notifier"
  local el verb
  el=$(profile_element)
  if [ -n "$el" ]; then
    say "Already installed, updating it."
    nix profile upgrade "$el"
  else
    verb=install
    nix profile add --help >/dev/null 2>&1 && verb=add
    nix profile "$verb" "$REF"
  fi
  local bin
  bin=$(profile_bin) || die "installed, but $NAME is not in your Nix profile's bin folder."

  mkdir -p "$(dirname "$CONFIG")"
  if [ -f "$CONFIG" ]; then
    say "Keeping your settings in $CONFIG"
  else
    cat >"$CONFIG" <<EOF
$MARK
# Change these in the app's Settings window, or here.
flake_path = "$flake"
host_attr = "$host"
interval = 21600
notify = true
EOF
    say "Settings saved to $CONFIG"
  fi

  step "4/4  Starting it with your desktop"
  local path="/run/wrappers/bin:/run/current-system/sw/bin:$bin"
  stop_running
  if systemctl --user is-active -q graphical-session.target 2>/dev/null; then
    mkdir -p "$(dirname "$UNIT")"
    cat >"$UNIT" <<EOF
$MARK
[Unit]
Description=NixOS flake update tray notifier
After=graphical-session.target
PartOf=graphical-session.target

[Service]
ExecStart=$bin/$NAME run
Environment=PATH=$path
Environment=NIXOS_UPDATE_NOTIFIER_SERVICE=1
Restart=on-failure
RestartSec=5

[Install]
WantedBy=graphical-session.target
EOF
    rm -f "$AUTOSTART"
    systemctl --user daemon-reload
    systemctl --user enable --now "$NAME.service"
    say "Runs as a user service; it starts with every login."
  else
    mkdir -p "$(dirname "$AUTOSTART")"
    cat >"$AUTOSTART" <<EOF
$MARK
[Desktop Entry]
Type=Application
Name=NixOS update notifier
Exec=env PATH=$path NIXOS_UPDATE_NOTIFIER_SERVICE=1 $bin/$NAME run
NoDisplay=true
X-GNOME-Autostart-enabled=true
EOF
    rm -f "$UNIT"
    PATH=$path NIXOS_UPDATE_NOTIFIER_SERVICE=1 setsid -f "$bin/$NAME" run >/dev/null 2>&1 </dev/null
    say "Starts from your desktop's autostart folder; it is running now."
  fi

  printf '\n\033[1;32mDone.\033[0m Look for the icon in your system tray.\n'
  say "Update it later by running the same command again."
  say "Remove it with: nix run github:gotoel/nixos-update-notifier#uninstall"
}

do_uninstall() {
  managed_elsewhere
  step "Removing the NixOS update notifier"
  stop_running
  if [ -f "$UNIT" ]; then
    rm -f "$UNIT"
    systemctl --user daemon-reload || true
    say "Removed the user service."
  fi
  if [ -f "$AUTOSTART" ] && grep -qF "$MARK" "$AUTOSTART"; then
    rm -f "$AUTOSTART"
    say "Removed the autostart entry."
  fi
  local el
  el=$(profile_element)
  if [ -n "$el" ]; then
    nix profile remove "$el"
    say "Removed it from your Nix profile."
  fi
  [ -f "$CONFIG" ] && say "Kept your settings in $CONFIG (delete it if you like)."
  printf '\n\033[1;32mDone.\033[0m\n'
}

case "${1:-install}" in
install) shift || true; do_install "$@" ;;
uninstall) do_uninstall ;;
*) die "use install or uninstall" ;;
esac
