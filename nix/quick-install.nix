# `nix run github:gotoel/nixos-update-notifier#install` (and #uninstall): sets the notifier up
# for a user without touching their flake. The script is nix/quick-install.sh.
{ pkgs }:
let
  script = pkgs.writeShellApplication {
    name = "nixos-update-notifier-quick-install";
    # nix and systemctl are deliberately the system's own, from the user's PATH.
    runtimeInputs = [
      pkgs.coreutils
      pkgs.gnugrep
      pkgs.gnused
      pkgs.jq
      pkgs.procps
      pkgs.util-linux
    ];
    text = builtins.readFile ./quick-install.sh;
  };
  app = cmd: description: {
    type = "app";
    program = toString (
      pkgs.writeShellScript "nixos-update-notifier-${cmd}" ''exec ${script}/bin/nixos-update-notifier-quick-install ${cmd} "$@"''
    );
    meta.description = description;
  };
in
{
  inherit script;
  apps = {
    install = app "install" "Install the notifier for this user and start it with the desktop";
    uninstall = app "uninstall" "Remove what the install app set up";
  };
}
