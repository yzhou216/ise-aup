# SPDX-FileCopyrightText: 2026 Yiyu Zhou <yiyu@yiyuzhou.io>
#
# SPDX-License-Identifier: GPL-3.0-or-later

{
  description = "Accepts the AUP of Cisco ISE hotspot captive portals";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-parts = {
      url = "github:hercules-ci/flake-parts";
      inputs.nixpkgs-lib.follows = "nixpkgs";
    };
    treefmt-nix = {
      url = "github:numtide/treefmt-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    inputs@{ flake-parts, ... }:
    flake-parts.lib.mkFlake { inherit inputs; } {
      imports = [ inputs.treefmt-nix.flakeModule ];
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
      ];
      flake.nixosModules = rec {
        default = ise-aup;
        ise-aup = flake-parts.lib.importApply ./nix/nixos-module.nix { inherit (inputs) self; };
      };
      flake.darwinModules = rec {
        default = ise-aup;
        ise-aup = flake-parts.lib.importApply ./nix/darwin-module.nix { inherit (inputs) self; };
      };
      perSystem =
        {
          config,
          lib,
          pkgs,
          system,
          ...
        }:
        let
          inherit (pkgs.stdenv.hostPlatform) isLinux;
          crate = (lib.importTOML ./Cargo.toml).package;
          rustfmt = pkgs.rustfmt.override { asNightly = true; };
          unit = "lib/systemd/system/ise-aup.service";
        in
        {
          packages = {
            default = config.packages.ise-aup;

            ise-aup = pkgs.rustPlatform.buildRustPackage {
              pname = crate.name;
              inherit (crate) version;
              src = lib.fileset.toSource {
                root = ./.;
                fileset = lib.fileset.unions [
                  ./Cargo.toml
                  ./Cargo.lock
                  ./src
                  ./systemd
                ];
              };
              cargoLock.lockFile = ./Cargo.lock;
              postInstall = lib.optionalString isLinux ''
                install -Dm644 systemd/ise-aup.service "$out/${unit}"
                substituteInPlace "$out/${unit}" \
                  --replace-fail /usr/local/bin/ise-aup "$out/bin/ise-aup"
              '';
              meta = {
                inherit (crate) description;
                homepage = crate.repository;
                license = lib.licenses.gpl3Plus;
                mainProgram = crate.name;
              };
            };
          };

          devShells.default = pkgs.mkShell {
            inputsFrom = [ config.packages.default ];
            packages = [
              rustfmt
            ]
            ++ (with pkgs; [
              clippy
              reuse
              rust-analyzer
            ]);
            env.RUSTFMT = lib.getExe rustfmt;
          };

          checks = {
            inherit (config.packages) default;
            reuse = pkgs.runCommandLocal "reuse-lint" { nativeBuildInputs = with pkgs; [ reuse ]; } ''
              reuse --root ${./.} lint
              touch "$out"
            '';
          }
          // lib.optionalAttrs isLinux {
            # Unit that the module enables, which builds only if it evaluates
            nixos-module =
              (inputs.nixpkgs.lib.nixosSystem {
                modules = [
                  inputs.self.nixosModules.default
                  {
                    boot.isContainer = true;
                    nixpkgs.hostPlatform = system;
                    services.ise-aup.enable = true;
                    system.stateVersion = lib.trivial.release;
                  }
                ];
              }).config.systemd.units."ise-aup.service".unit;
          };

          treefmt = {
            projectRootFile = "flake.nix";
            programs = {
              nixfmt.enable = true;
              rumdl-format.enable = true;
              rustfmt = {
                enable = true;
                package = rustfmt;
                inherit (crate) edition;
              };
              taplo.enable = true;
              xmllint.enable = true;
              yamlfmt = {
                enable = true;
                settings.formatter.retain_line_breaks_single = true; # Blank line after the license
              };
            };
            settings.formatter.xmllint.includes = [ "*.plist" ];
          };
        };
    };
}
