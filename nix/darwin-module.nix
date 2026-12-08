# SPDX-FileCopyrightText: 2026 Yiyu Zhou <yiyu@yiyuzhou.io>
#
# SPDX-License-Identifier: GPL-3.0-or-later

# nix-darwin module that runs ise-aup in watch mode as a launchd agent of the
# primary user, as launchd/io.yiyuzhou.ise-aup.plist does.  The flake applies
# it to itself, so that the package defaults to its own build for the host.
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
        Whether to run ise-aup as a launchd agent of
        {option}`system.primaryUser`, which accepts the AUP of a Cisco ISE
        hotspot portal whenever this machine gains an address.  That covers
        joining a network as well as a new private Wi-Fi address, which the
        portal sees as a new device.  The agent logs to
        {file}`/tmp/ise-aup.log`.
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

    launchd.user.agents.ise-aup = {
      serviceConfig = {
        # Label of the shipped property list, which replaces an agent
        # installed from it rather than doubling it
        Label = "io.yiyuzhou.ise-aup";
        ProgramArguments = [
          (lib.getExe cfg.package)
          "--watch"
        ];
        RunAtLoad = true;
        KeepAlive = true;
        StandardOutPath = "/tmp/ise-aup.log";
        StandardErrorPath = "/tmp/ise-aup.log";
      };
      managedBy = "services.ise-aup.enable";
    };
  };
}
