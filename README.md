<!--
SPDX-FileCopyrightText: 2026 Yiyu Zhou <yiyu@yiyuzhou.io>

SPDX-License-Identifier: GPL-3.0-or-later
-->

# ise-aup

Accepts the AUP of Cisco ISE hotspot captive portals

Many campus and corporate guest networks run on Cisco Identity Services
Engine (ISE), whose hotspot portal asks for nothing but a click on "Accept"
under an acceptable use policy (AUP).  ISE remembers that click per MAC
address, so a machine that randomizes its MAC address, as iwd,
NetworkManager, and macOS can, gets the portal again with every new address.
`ise-aup` clicks for it, once by hand or as a daemon that watches for new
network addresses.

## How it works

1. Plain HTTP requests to the connectivity checks of Google, Mozilla, and
   Apple tell an open network from one that ISE intercepts, and the
   interception leads to the portal page under `/portal/`.
2. The AUP form on that page is submitted with the session token and portal
   session ID that ISE embeds in the page.
3. ISE then needs a change of authorization (CoA), which re-authorizes the
   MAC address at the wireless controller.  The page script names the
   endpoints, usually `DoCoA.action` and `CheckCoAStatus.action`, which
   `ise-aup` calls the way the page would.
4. The connectivity checks run again until the network is open.

In watch mode, it does this at start and whenever any interface gains a
routable address, through netwatcher, which uses netlink on Linux and the
routing socket on Darwin and the BSDs.

## Limitations

Only hotspot portals, the kind with an AUP and no login, are supported.
Portals that ask for credentials, an access code, or self-registration stop
at their first page, and so do post-access banners that need a click to
continue.  `ise-aup` has only been tested on the portal of the University of
San Francisco; reports from other networks are welcome.

On a captive network that is not ISE, watch mode logs that it could not tell
whether the machine is online, and leaves the network alone.

## Installing

### NixOS

Add the flake as an input and enable the module:

```nix
{
  inputs.ise-aup = {
    url = "github:yzhou216/ise-aup";
    inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs =
    { nixpkgs, ise-aup, ... }:
    {
      nixosConfigurations.example = nixpkgs.lib.nixosSystem {
        modules = [
          ise-aup.nixosModules.default
          { services.ise-aup.enable = true; }
        ];
      };
    };
}
```

### nix-darwin

Add the same input, and import `ise-aup.darwinModules.default` into the
Darwin system with `services.ise-aup.enable = true`.  The module runs
`ise-aup` as a launchd agent of `system.primaryUser`, which logs to
`/tmp/ise-aup.log`.

### Other GNU/Linux systems

```sh
cargo build --release
sudo install -m 755 target/release/ise-aup /usr/local/bin/
sudo install -m 644 systemd/ise-aup.service /etc/systemd/system/
sudo systemctl enable --now ise-aup
```

The service runs as a dynamic user without privileges, and logs to the
journal: `journalctl -u ise-aup`.

### Darwin

```sh
cargo build --release
sudo install -m 755 target/release/ise-aup /usr/local/bin/
cp launchd/io.yiyuzhou.ise-aup.plist ~/Library/LaunchAgents/
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/io.yiyuzhou.ise-aup.plist
```

It logs to `/tmp/ise-aup.log`.

## Usage

```text
ise-aup [--watch] [PORTAL_URL]
```

Without arguments, `ise-aup` accepts the portal once if the network is
behind one, and exits.  If detection fails, pass the URL of the portal page
as a browser shows it.  With `--watch`, it keeps running and accepts again
on every new address.

## Building

`nix build` builds the package, and `nix flake check` runs the tests and
lints.  In `nix develop`, `cargo build` and `cargo test` work as usual, and
`nix fmt` formats everything.

## License

GPL-3.0-or-later
