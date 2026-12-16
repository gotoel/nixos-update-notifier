# nixos-update-notifier

A tray update notifier for flake-based NixOS: click the tray icon, see what's new, install it all in one go.

## Quick start

```bash
nix run github:gotoel/nixos-update-notifier#install
```

Run it as your normal user. It finds your NixOS flake, installs the notifier and starts it with your desktop. No config to edit.

Run it again to update. Remove it with `nix run github:gotoel/nixos-update-notifier#uninstall`.

<picture>
  <source srcset="../docs/fork/hero.avif" type="image/avif">
  <img src="../docs/fork/hero.gif" alt="Click the tray icon, open the update window, Install all, up to date" width="100%">
</picture>

## Or add it to your flake

For people who keep everything in their config.

```nix
# flake.nix
inputs.nixos-update-notifier = {
  url = "github:gotoel/nixos-update-notifier";
  inputs.nixpkgs.follows = "nixpkgs";
};
```

```nix
# home-manager
imports = [ inputs.nixos-update-notifier.homeManagerModules.default ];
services.nixos-update-notifier = {
  enable = true;
  flakePath = "/home/you/nixos";
  hostAttr = "your-host";
};
```

Every option is in the [original README](../README.md#configuration).

## Needs

- NixOS set up as a flake, in a folder you own (the installer tells you if it isn't)
- A desktop with a system tray (KDE Plasma, or GNOME with the AppIndicator extension)

---

Built on [stuckj/nixos-update-notifier](https://github.com/stuckj/nixos-update-notifier): the update checking is all theirs, this fork redesigns the app and the tray. It follows their releases automatically.
