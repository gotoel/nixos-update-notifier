# nixos-update-notifier, Windows 11 look

A tray update notifier for flake-based NixOS that looks and works like Windows Update.

<picture>
  <source srcset="../docs/fork/hero.avif" type="image/avif">
  <img src="../docs/fork/hero.gif" alt="Click the tray icon, open the update window, Install all, up to date" width="100%">
</picture>

## Install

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

---

Built on [stuckj/nixos-update-notifier](https://github.com/stuckj/nixos-update-notifier): the update checking is all theirs, this fork changes the windows and the tray. It follows their releases automatically.
