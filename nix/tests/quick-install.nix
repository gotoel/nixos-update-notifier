# VM test for the one-line install (nix/quick-install.sh), offline: the package comes from the
# store instead of GitHub. Build with:
#   nix build --impure --expr '(import ./nix/tests/quick-install.nix { flake = builtins.getFlake (toString ./.); })'
{ flake }:
let
  system = "x86_64-linux";
  pkgs = flake.inputs.nixpkgs.legacyPackages.${system};
  package = flake.packages.${system}.default;
  qi = import ../quick-install.nix { inherit pkgs; };
  script = "${qi.script}/bin/nixos-update-notifier-quick-install";
in
pkgs.testers.runNixOSTest {
  name = "quick-install";
  nodes.machine = {
    users.users.alice = {
      isNormalUser = true;
      uid = 1000;
    };
    nix.settings.experimental-features = [ "nix-command" "flakes" ];
    nix.settings.flake-registry = "";
    system.extraDependencies = [ package qi.script ];
    # Lets the test bring graphical-session.target up without a desktop.
    systemd.user.services.fake-session = {
      wants = [ "graphical-session.target" ];
      before = [ "graphical-session.target" ];
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
        ExecStart = "${pkgs.coreutils}/bin/true";
      };
    };
    virtualisation.memorySize = 2048;
  };

  testScript = ''
    def alice(cmd, ok=True):
        full = (
            "su - alice -c 'export XDG_RUNTIME_DIR=/run/user/1000 "
            "DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus "
            "NUN_INSTALL_REF=${package}; " + cmd + "'"
        )
        return machine.succeed(full) if ok else machine.fail(full)

    machine.wait_for_unit("multi-user.target")
    machine.succeed("loginctl enable-linger alice")
    machine.wait_for_unit("user@1000.service")

    # A flake with two hosts; the VM's hostname is "machine".
    alice("mkdir -p ~/nixos && printf %s \"{ outputs = { self }: { nixosConfigurations = { machine = { }; laptop = { }; }; }; }\" > ~/nixos/flake.nix")

    with subtest("refuses a flake the user cannot write"):
        machine.succeed("mkdir -p /srv/rootflake && cp /home/alice/nixos/flake.nix /srv/rootflake/")
        out = alice("${script} install --flake /srv/rootflake 2>&1 || true")
        assert "not writable by you" in out, out

    with subtest("install without a graphical session: autostart entry"):
        out = alice("${script} install 2>&1")
        print(out)
        assert "Using /home/alice/nixos" in out and "Using machine" in out, out
        alice("nix profile list | grep -q nixos-update-notifier")
        cfg = alice("cat ~/.config/nixos-update-notifier/config.toml")
        assert 'flake_path = "/home/alice/nixos"' in cfg and 'host_attr = "machine"' in cfg, cfg
        desk = alice("cat ~/.config/autostart/nixos-update-notifier.desktop")
        assert "nixos-update-notifier run" in desk, desk
        alice("test ! -e ~/.config/systemd/user/nixos-update-notifier.service")

    with subtest("running it again updates and keeps the settings"):
        alice("sed -i s/^interval.*/interval=3600/ ~/.config/nixos-update-notifier/config.toml")
        out = alice("${script} install 2>&1")
        print(out)
        assert "Already installed" in out and "Keeping your settings" in out, out
        alice("grep -qx interval=3600 ~/.config/nixos-update-notifier/config.toml")

    with subtest("install with a graphical session: user service"):
        alice("systemctl --user start fake-session.service")
        alice("systemctl --user is-active graphical-session.target")
        out = alice("${script} install 2>&1")
        print(out)
        alice("systemctl --user is-enabled nixos-update-notifier.service")
        alice("test ! -e ~/.config/autostart/nixos-update-notifier.desktop")
        unit = alice("cat ~/.config/systemd/user/nixos-update-notifier.service")
        assert "ExecStart=" in unit and "/bin/nixos-update-notifier run" in unit, unit
        # The service ran with the written settings; this VM has no system tray, so the
        # daemon stops at registering its icon, which proves it got that far.
        machine.wait_until_succeeds("journalctl -b | grep -q \"nixos-update-notifier.*StatusNotifierWatcher\"", timeout=30)
        assert "TOML" not in machine.succeed("journalctl -b _UID=1000")

    with subtest("uninstall removes everything but the settings"):
        out = alice("${script} uninstall 2>&1")
        print(out)
        alice("test ! -e ~/.config/systemd/user/nixos-update-notifier.service")
        alice("test ! -e ~/.config/autostart/nixos-update-notifier.desktop")
        alice("! nix profile list | grep -q nixos-update-notifier")
        alice("test -f ~/.config/nixos-update-notifier/config.toml")
  '';
}
