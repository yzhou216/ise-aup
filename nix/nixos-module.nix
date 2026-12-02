# SPDX-FileCopyrightText: 2026 Yiyu Zhou <yiyu@yiyuzhou.io>
#
# SPDX-License-Identifier: GPL-3.0-or-later

# NixOS module that runs ise-aup in watch mode, with the systemd unit that the
# package installs from systemd/ise-aup.service.  The flake applies it to
# itself, so that the package defaults to its own build for the host.
{ self }:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.services.ise-aup;
in
{
  options.services.ise-aup = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = false;
      example = true;
      description = ''
        Whether to run ise-aup as a system service, which accepts the AUP of
        a Cisco ISE hotspot portal whenever this machine gains an address.
        That covers joining a network as well as a new random MAC address
        from iwd or NetworkManager, which the portal sees as a new device.
      '';
    };

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      defaultText = lib.literalExpression "inputs.ise-aup.packages.\${pkgs.stdenv.hostPlatform.system}.default";
      description = ''
        ise-aup package to run, also installed so that ise-aup can be run by
        hand.  The default comes from the ise-aup flake, built with its own
        Nixpkgs input, or with the configuration's when that input follows
        it.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ cfg.package ];
    systemd.packages = [ cfg.package ];
    systemd.services.ise-aup.wantedBy = [ "multi-user.target" ];
  };
}
